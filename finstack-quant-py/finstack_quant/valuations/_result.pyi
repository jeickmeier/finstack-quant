"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/result.rs``."""

from __future__ import annotations

from finstack_quant.models.capture import PricingCapture
from finstack_quant.models.monte_carlo import MoneyEstimate

from collections.abc import Sequence
import datetime
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.valuations import MetricFailure
from finstack_quant.core.money import Money
from finstack_quant.reporting.accessors import ValuationResultPlots
from finstack_quant.core.table import ArrowTable

class ValuationResult(_FactoryOnly):
    """
    Valuation envelope: PV, currency, risk metrics, covenant reports, and JSON round-trip.

    Returned directly by the ``price_*`` helpers; :meth:`from_json` rebuilds one
    from a previously serialized payload.

    Metric keys are fully qualified and literal (``pv01::USD-OIS``,
    ``bucketed_dv01::USD-OIS::10y``); ``result["dv01"]`` / :meth:`get_metric`
    read one measure, :attr:`metrics` is the whole dict, :meth:`metric_units`
    labels every key (``ytm`` is a decimal, ``par_spread`` is basis points,
    ``dv01`` is currency per bp). :meth:`to_arrow`, :meth:`to_pandas`, and
    :meth:`to_polars` export one wide row; :meth:`to_long_table` is tidy
    ``metric / curve / bucket / value``.

    ``details`` is the optional tagged model-specific pricing payload; ``meta``
    is the Rust ``ResultsMeta`` policy stamp (numeric mode, rounding, FX, timing).
    Two results compare equal when their JSON documents are identical.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument
    >>> as_of = datetime.date(2024, 1, 15)
    >>> spec = {
    ...     "fixed": {
    ...         "coupon_type": "cash",
    ...         "rate": "0.05",
    ...         "schedule": {
    ...             "frequency": {"count": 6, "unit": "months"},
    ...             "day_count": "30_360",
    ...             "business_day_convention": "following",
    ...             "calendar_id": "weekends_only",
    ...             "stub": "none",
    ...             "grid": "natural",
    ...             "payment_lag_days": 0,
    ...             "adjust_accrual_dates": False,
    ...         },
    ...     }
    ... }
    >>> bond = (
    ...     Bond
    ...     .builder()
    ...     .id("B")
    ...     .notional(Money(1000.0, Currency("USD")))
    ...     .issue_date(as_of)
    ...     .maturity(datetime.date(2026, 1, 15))
    ...     .cashflow_spec(spec)
    ...     .quote_compounding("semi_annual")
    ...     .discount_curve_id("USD-OIS")
    ...     .settlement_convention({"settlement_days": 0, "settlement_calendar_id": "weekends_only"})
    ...     .build()
    ... )
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
    >>> result = price_instrument(bond, market, "2024-01-15", metrics=["ytm", "dv01"])
    >>> from math import isclose
    >>> # Four discounted semiannual payments, allowing for floating-point error.
    >>> isclose(result.price, 1018.1593851007, rel_tol=0, abs_tol=1e-9)
    True
    >>> result.instrument_id, result.currency
    ('B', 'USD')
    >>> sorted(result.metrics) == ["dv01", "ytm"] and "ytm" in result
    True
    >>> result.metric_units()["ytm"]
    'decimal'
    >>> isinstance(result.meta, dict) and result.details is None
    True

    """

    @staticmethod
    def from_json(json: str) -> ValuationResult:
        """
        Deserialize a ``ValuationResult`` from JSON.

        Parameters
        ----------
        json : str
            JSON string produced by ``to_json``.

        Returns
        -------
        ValuationResult
            Parsed ``ValuationResult`` instance.

        Examples
        --------
        >>> import datetime
        >>> from finstack_quant.core.currency import Currency
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.valuations import ValuationResult
        >>> from finstack_quant.valuations.instruments import Bond, price_instrument
        >>> as_of = datetime.date(2024, 1, 15)
        >>> spec = {
        ...     "fixed": {
        ...         "coupon_type": "cash",
        ...         "rate": "0.05",
        ...         "schedule": {
        ...             "frequency": {"count": 6, "unit": "months"},
        ...             "day_count": "30_360",
        ...             "business_day_convention": "following",
        ...             "calendar_id": "weekends_only",
        ...             "stub": "none",
        ...             "grid": "natural",
        ...             "payment_lag_days": 0,
        ...             "adjust_accrual_dates": False,
        ...         },
        ...     }
        ... }
        >>> bond = (
        ...     Bond
        ...     .builder()
        ...     .id("B")
        ...     .notional(Money(1000.0, Currency("USD")))
        ...     .issue_date(as_of)
        ...     .maturity(datetime.date(2026, 1, 15))
        ...     .cashflow_spec(spec)
        ...     .quote_compounding("semi_annual")
        ...     .discount_curve_id("USD-OIS")
        ...     .build()
        ... )
        >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
        >>> result = ValuationResult.from_json(price_instrument(bond, market, "2024-01-15").to_json())
        >>> from math import isclose
        >>> # Four discounted semiannual payments, allowing for floating-point error.
        >>> isclose(result.price, 1018.1593851007, rel_tol=0, abs_tol=1e-9)
        True
        >>> result.instrument_id, result.currency
        ('B', 'USD')

        Raises
        ------
        ValueError
            If ``json`` is malformed or cannot be deserialized as a valuation result.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this result to compact canonical JSON.

        Returns
        -------
        str
            Compact canonical JSON string accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def plot(self) -> ValuationResultPlots:
        """
        Charts of this valuation.

        Choose a chart by name, such as ``result.plot.key_rate_dv01()``. A
        valuation has no main chart, so ``result.plot()`` raises ``TypeError``. See
        :class:`~finstack_quant.reporting.accessors.ValuationResultPlots`.

        Returns
        -------
        ValuationResultPlots
            Chart helper bound to this valuation.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def capture(self) -> PricingCapture | None:
        """Inspect observations of the base valuation.

        Returns
        -------
        PricingCapture | None
            Requested path or tree diagnostics, or None when capture was disabled.
            Check ``error`` before consuming data. Metric bumps and solver
            iterations are excluded.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def instrument_id(self) -> str:
        """
        Instrument identifier assigned by the pricer.

        Returns
        -------
        str
            Instrument ID string.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def as_of(self) -> datetime.date:
        """
        Valuation date (T+0) for the calculation.

        Returns
        -------
        datetime.date
            The valuation date stamped on this result.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def schema_version(self) -> int:
        """
        Wire-format schema version of the result envelope.

        Returns
        -------
        int
            Schema version number (currently ``1``).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def price(self) -> float:
        """
        Present value amount (NPV).

        Returns
        -------
        float
            PV amount as a float.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def value(self) -> Money:
        """
        Present value as a currency-tagged ``Money`` (exact Decimal amount).

        Returns
        -------
        Money
            The valuation amount with its currency; ``value.amount`` is the
            ``float`` view, ``value.amount_decimal`` the exact ``decimal.Decimal``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def currency(self) -> str:
        """
        Currency code for the present value.

        Returns
        -------
        str
            Currency code string.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def metrics(self) -> dict[str, float]:
        """
        All computed measures as ``{metric_key: value}`` in computation order.

        Keys are literal composite keys (``"bucketed_dv01::USD-OIS::10y"``).
        The present value is not a measure; read :attr:`price` / :attr:`value`.

        Returns
        -------
        dict[str, float]
            Insertion-ordered measure map (a fresh dict on every access).

        Notes
        -----
        This accessor does not raise; it returns the stored values.
        """
        ...

    def get_metric(self, key: str) -> float | None:
        """
        Return a scalar risk measure by string key.

        Parameters
        ----------
        key : str
            Canonical metric identifier (``"ytm"``, ``"dv01"``, ``"pv01::USD-OIS"``).
            Lookup matches the stored wire key exactly.

        Returns
        -------
        float or None
            Metric value, or ``None`` if missing.

        Notes
        -----
        This method does not raise; a missing result is ``None`` rather than an exception.
        """
        ...

    def __getitem__(self, key: str) -> float:
        """
        ``result[key]``: scalar measure by key.

        Parameters
        ----------
        key : str
            Metric key in canonical wire form; lookup is exact.

        Returns
        -------
        float
            Metric value.

        Raises
        ------
        KeyError
            If ``key`` is not a measure of this result; the message names the
            five closest keys present.
        """
        ...

    def __contains__(self, key: str) -> bool:
        """
        ``key in result``: whether a measure with this key is present.

        Parameters
        ----------
        key : str
            Metric key in canonical wire form; lookup is exact.

        Returns
        -------
        bool
            ``True`` when the measure exists.

        Notes
        -----
        This method does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool:
        """
        Structural equality: ``True`` when both JSON documents are identical.

        Parameters
        ----------
        other : object
            Any object; non-``ValuationResult`` values compare unequal.

        Returns
        -------
        bool
            Whether the two results serialize identically (including ``meta``).

        Notes
        -----
        This method does not raise. Results are unhashable.
        """
        ...

    def metric_series(self, base: str) -> list[tuple[list[str], float]]:
        """
        Return decoded components and values for a composite base metric.

        Entries retain the deterministic insertion order of the serialized
        ``measures`` map. The scalar aggregate stored directly under ``base``
        is excluded. Canonical wire keys decode to unique coordinates.

        Parameters
        ----------
        base : str
            Unqualified metric base key, such as ``"bucketed_dv01"``, used to
            select its encoded coordinate series from the valuation measures.

        Returns
        -------
        list[tuple[list[str], float]]
            Ordered ``(coordinate_components, value)`` pairs for matching
            composite metrics; the scalar aggregate stored at ``base`` is omitted.

        Raises
        ------
        ValueError
            If the base metric key is not canonically encoded.
        """
        ...

    def metric_series_table(self, base: str) -> ArrowTable:
        """
        Tidy ``ArrowTable`` of one composite base metric.

        Parameters
        ----------
        base : str
            Unqualified base metric such as ``"bucketed_dv01"`` or ``"pv01"``.

        Returns
        -------
        ArrowTable
            Columns ``metric`` (the base), ``curve`` (first component),
            ``bucket`` (remaining components joined with ``::``, or ``None``)
            and ``value``; the scalar aggregate stored under ``base`` is
            excluded, matching :meth:`metric_series`.

        Raises
        ------
        ValueError
            If the rows cannot be serialized into an Arrow table.
        """
        ...

    def to_long_table(self) -> ArrowTable:
        """
        Every measure as one tidy row in an ``ArrowTable``.

        Returns
        -------
        ArrowTable
            Columns ``metric`` (base name), ``curve`` (first composite
            component or ``None``), ``bucket`` (second and later components
            joined with ``::``, or ``None``) and ``value``, in computation
            order. Pivot the pandas export with
            ``res.to_long_table().to_pandas().pivot(index="bucket", columns="curve")``.

        Raises
        ------
        ValueError
            If the rows cannot be serialized into an Arrow table.
        """
        ...

    def metric_units(self) -> dict[str, str]:
        """
        Unit family of every measure, keyed by metric key.

        Returns
        -------
        dict[str, str]
            One of ``"currency"`` (PV components and currency-per-bump
            sensitivities: the bump is part of each metric's definition, so
            ``dv01``, ``cs01`` and ``rho`` are per 1 bp and ``vega`` per 1
            volatility point), ``"decimal"``
            (``ytm``, ``z_spread``, ``par_rate``, probabilities),
            ``"basis_points"`` (``par_spread``), ``"years"`` (durations, WAL),
            ``"percent"`` (5.0 means 5%), ``"dimensionless"`` (ratios, counts,
            discount factors), or ``"unknown"`` (undeclared units). Futures
            contract marks resolve to ``"price_points"``, ``"index_points"``,
            ``"fx_rate"`` or ``"currency_per_unit"`` according to the producer.
            Composite keys inherit their base metric's unit.

        Notes
        -----
        This method does not raise; it returns the derived mapping. The
        ``rho`` metric is per 1 bp, whereas
        ``finstack_quant.models.bs_greeks(...).rho_r`` is per unit of decimal rate,
        without discrete dividends the metric equals ``rho_r / 10_000`` times
        the position quantity (discrete dividends add an escrowed-spot term).
        """
        ...

    @property
    def provenance(self) -> dict[str, Any] | None:
        """
        How the result was produced, or ``None`` for a result built directly.

        Returns
        -------
        dict[str, Any] or None
            Decoded Rust ``ValuationProvenance`` document: ``model`` (the
            registered model key that priced the instrument),
            ``requested_as_of`` (the ISO date the caller asked for; ``as_of``
            is the effective date after the instrument resolved it),
            ``market_dependencies`` (curve, surface, scalar, FX and series
            identifiers the instrument declares it reads) and, when present,
            ``scenario_price_shock_decimal`` (shock already applied to the
            value, ``-0.10`` = multiplied by 0.90) and ``sensitivity_bumps``
            (``rate_bump_bp``, ``credit_spread_bump_bp``, ``spot_bump_decimal``,
            ``vol_bump_decimal`` and optional ``ytm_bump_bp`` in force for the
            requested metrics).

        Raises
        ------
        ValueError
            If the provenance cannot be serialized to a Python object.
        """
        ...

    @property
    def explanation(self) -> dict[str, Any] | None:
        """
        Computation explanation trace, or ``None`` when tracing was not enabled.

        Request it with ``price_instrument(..., extras={"explain": True})``. Tabulate the
        entries with ``pandas.DataFrame(result.explanation["entries"])``.

        Returns
        -------
        dict[str, Any] or None
            Decoded Rust ``ExplanationTrace`` document: ``type``, ``entries``
            (each tagged by ``kind``: ``cashflow_pv`` rows carry ``date``,
            ``cashflow_amount``, ``discount_factor``, ``curve_id``,
            ``pv_amount`` and optional ``survival_probability``) and
            ``truncated`` when the entry cap was reached. Generic pricing traces
            include ``total_entries`` before truncation or, if decomposition failed,
            ``unavailable_reason`` and no rows. The price remains valid.

        Raises
        ------
        ValueError
            If the trace cannot be serialized to a Python object.
        """
        ...

    @staticmethod
    def concat(results: Sequence[ValuationResult]) -> ArrowTable:
        """Collect one wide row per result in input order.

        Parameters
        ----------
        results : Sequence[ValuationResult]
            Ordered typed result objects. Each row contains the valuation date,
            PV, currency and its computed measures. Metric columns appear in
            order of first occurrence; missing measures are null.

        Returns
        -------
        ArrowTable
            Wide Arrow table in the :meth:`to_arrow` column order. An empty
            sequence returns a zero-row table with the standard identity
            columns.

        Raises
        ------
        TypeError
            If the input is not a sequence of typed results.
        ValueError
            If a result cannot be projected as a wide row.

        Examples
        --------
        >>> from finstack_quant.valuations import ValuationResult
        >>> ValuationResult.concat([]).to_pandas().empty
        True
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the headline result as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``instrument_id``, ``as_of_date`` (ISO 8601 string), ``pv``,
        ``currency``, then one column per metric key in ``measures``
        insertion order.

        Returns
        -------
        ArrowTable
            Single-row Arrow table with the identity columns followed by one
            column per metric.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the headline result as a single-row pandas ``DataFrame``.

        Columns: ``instrument_id``, ``as_of_date`` (ISO 8601 string), ``pv``,
        ``currency``, then one column per metric key in ``measures``
        insertion order. Stack a book with ``ValuationResult.concat(results).to_pandas()``.

        Returns
        -------
        pd.DataFrame
            Single-row DataFrame with the identity columns followed by one
            column per metric.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be serialized into a table.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the headline result as a single-row Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            Single-row DataFrame with the identity columns followed by one
            column per metric.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be serialized into a table.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the headline result as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Single-row table with the identity columns followed by one
            column per metric.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the result cannot be serialized into a table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @property
    def metric_conventions(self) -> dict[str, dict[str, Any]]:
        """
        Economic conventions (unit, normalization, denominator) recorded for each metric key.

        Returns
        -------
        dict[str, dict[str, Any]]
            Mapping from fully qualified metric key to its serialized
            ``MetricConvention`` dictionary (``unit``, and optional
            ``normalization`` and ``denominator``).

        Raises
        ------
        ValueError
            If a convention entry cannot be serialized to a Python object.
        """
        ...

    @property
    def meta(self) -> dict[str, Any]:
        """
        Policy stamps from the Rust ``ResultsMeta`` envelope.

        Keys include numeric mode, rounding context, optional FX policy, and
        the computation timestamp. Same serde shape as the WASM result object.

        Returns
        -------
        dict[str, Any]
            Decoded ``ResultsMeta`` document.

        Raises
        ------
        ValueError
            If the metadata cannot be serialized to a Python object.
        """
        ...

    @property
    def metric_failure(self) -> MetricFailure | None:
        """Describe an isolated risk failure after successful base pricing.

        Returns
        -------
        MetricFailure or None
            The failed metric or dependency in ``metric_id``, the other
            ``withheld_metrics``, the typed ``cause`` and diagnostic ``message``.
            Returns ``None`` for successful enrichment or a PV-only request.

        Raises
        ------
        ValueError
            If the diagnostic cannot be converted to a Python object.
        """
        ...

    @property
    def estimates(self) -> dict[str, MoneyEstimate]:
        """
        Named Monte Carlo estimates the pricer reported beside the value.

        A stochastically drawn revolving facility reports ``"pv"`` (the
        facility value) and ``"draw_spread_attribution"`` (the value to the lender of
        draws at the contractual margin against each path's fair spread), both
        from the same paths, each with its mean, standard error, 95% interval
        and path counts in the commitment currency. Every other result returns
        an empty dict; a single-estimate Monte Carlo pricer publishes its
        estimate as the ``mc_*`` metrics (``mc_stderr``, ``mc_ci_95_low``, ...)
        instead.

        Returns
        -------
        dict[str, MoneyEstimate]
            Estimate name to typed estimate, in the pricer's order; empty when
            the pricer reported none.

        Notes
        -----
        This accessor does not raise.

        Examples
        --------
        >>> import datetime
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.valuations.instruments import Bond, price_instrument
        >>> as_of = datetime.date(2024, 1, 15)
        >>> bond = Bond.example().to_builder().id("B").discount_curve_id("USD-OIS").build()
        >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
        >>> price_instrument(bond, market, as_of).estimates  # deterministic pricing reports none
        {}
        """
        ...

    @property
    def details(self) -> dict[str, Any] | None:
        """
        Model-specific structured pricing detail, if the pricer emitted one.

        Tagged ``{"type": ..., "data": ...}`` document matching Rust
        ``ValuationDetails``. A stochastic ``"rates_credit"`` bond uses
        ``type="monte_carlo"``. Its ``data`` contains ``model_key``,
        sampling-only ``standard_error``, configured independent exercise-policy
        paths (``training_paths``) and their simulated count including
        antithetic partners (``training_simulated_paths``), configured
        independent make-whole-reference paths (``make_whole_training_paths``)
        and their simulated count (``make_whole_training_simulated_paths``),
        independent estimator paths (``estimator_paths``) and their simulated
        count (``simulated_paths``), ``seed`` (a decimal string of the unsigned
        64-bit seed), ``time_grid``, and the
        ``antithetic``, ``sobol``, and ``brownian_bridge`` flags. An unused
        training stage reports zero paths. ``standard_error`` measures
        pricing-path sampling uncertainty under the frozen fitted exercise
        policy and excludes regression approximation, time-grid discretization,
        and model error.

        A stochastic revolving facility uses ``type="revolving_credit"``.
        Its ``data["pv"]`` and ``data["draw_spread_attribution"]`` are serialized
        MoneyEstimate values for the full simulation, including paired
        estimator counts, standard errors and confidence intervals.
        Individual paths belong to ``result.capture.paths`` when requested.
        ``None`` when the envelope is scalar-only.

        Returns
        -------
        dict[str, Any] or None
            Decoded detail payload, or ``None`` when absent.

        Raises
        ------
        ValueError
            If the detail payload cannot be serialized to a Python object.
        """
        ...

    def __repr__(self) -> str:
        """Return a concise debug string for this result.

        Returns
        -------
        str
            ``ValuationResult(id=..., price=..., currency=..., metrics=...)`` text.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...
