"""Stub declarations mirroring ``finstack-quant-py/src/bindings/scenarios/engine.rs``."""

from __future__ import annotations

import datetime
import pandas as pd
import polars as pl
from collections.abc import Sequence
from typing import Any
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.valuations.instruments._instrument_input import _InstrumentInput
from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.table import ArrowTable
from finstack_quant.statements import FinancialModelSpec
from finstack_quant.scenarios._spec import ScenarioSpec

# Scenario application

class ApplicationReport(_FactoryOnly):
    """
    Report describing what a scenario application changed.

    Exposed as the :attr:`ApplicationResult.report` attribute of the result
    returned by :func:`apply_scenario`,
    as the ``report`` attribute of the ``ScenarioRevalueView`` returned by
    :func:`finstack_quant.portfolio.apply_scenario_and_revalue`, and as the
    ``report`` of each ``ScenarioPnlBatchItem`` returned by
    :func:`finstack_quant.portfolio.scenario_pnl`.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.scenarios import apply_scenario, compose_scenarios
    >>> report = apply_scenario(compose_scenarios([]), MarketContext(), "2025-01-15").report
    >>> (report.operations_applied, report.user_operations, report.warnings)
    (0, 0, [])
    """

    @property
    def operations_applied(self) -> int:
        """
        Number of effects successfully applied to the execution context.

        Returns
        -------
        int
            Low-level effect count. One user-level operation can produce zero,
            one, or many effects; inspect ``changes`` and ``warnings`` for
            coverage.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def user_operations(self) -> int:
        """
        Number of user-provided operations before hierarchy expansion.

        Returns
        -------
        int
            Count of operations as written in the ``ScenarioSpec``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def expanded_operations(self) -> int:
        """
        Number of operations the engine attempted after hierarchy expansion.

        Returns
        -------
        int
            Count of post-expansion operations, which may exceed
            :attr:`user_operations` when an operation fans out over a
            hierarchy.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def warnings(self) -> list[dict[str, Any]]:
        """
        Non-fatal warnings raised while applying the scenario.

        Returns
        -------
        list[dict[str, Any]]
            Structured warnings in emission order. Each dict carries a
            ``kind`` discriminator (``"unresolved_target"``,
            ``"tenor_extrapolated"``, ...) plus variant-specific fields. Empty when the scenario applied
            cleanly.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def warning_count(self) -> int:
        """
        Number of warnings raised while applying the scenario.

        Returns
        -------
        int
            ``len(warnings)``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def meta(self) -> dict[str, Any] | None:
        """
        Audit stamp: numeric mode, rounding context, and FX policy in force.

        Returns
        -------
        dict[str, Any] or None
            Policy stamp with ``numeric_mode``, ``rounding``,
            ``fx_policy_applied``, and ``version`` keys, or ``None`` when the
            engine recorded no stamp.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def changes(self) -> dict[str, Any]:
        """
        Metadata describing exactly which market state the effects changed.

        Returns
        -------
        dict[str, Any]
            Invalidation record with ``market_targets``,
            ``changed_instrument_indices``, ``as_of_changed`` and
            ``all_dirty`` keys, used
            downstream for precise cache invalidation.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def applied_shocks(self) -> list[dict[str, Any]]:
        """
        Size of every market and instrument shock applied, in application order.

        ``changes`` names which targets changed (deduplicated); this lists by
        how much, with one entry per accepted effect, so a target shocked
        several times appears several times.

        Returns
        -------
        list[dict[str, Any]]
            One dict per applied shock with these keys:

            - ``applies_to``: ``{"scope": "market", "target": {...}}`` with the
              same resolved target dict that ``changes["market_targets"]``
              carries, or ``{"scope": "instruments", "indices": [...]}`` with
              the zero-based inventory indices the shock changed.
            - ``shock``: a dict tagged by ``kind``. ``uniform`` (``value``,
              ``unit``) is one size for the whole target: a parallel curve or
              surface shift, or the shock to a price, an FX rate or
              instruments. ``key_rate`` (``time_years``, ``value``, ``unit``)
              is a triangular bump centred on one curve knot. ``nodes``
              (``nodes`` = list of ``{"tenor", "value"}``, ``unit``) lists the
              requested nodes of a curve rebuilt in one step. ``vol_bucket``
              (optional ``expiries_years`` and ``strikes``, ``value``,
              ``unit``) and ``detachment_bucket`` (``detachments_bp``,
              ``value``, ``unit``) are bucket shocks. ``unit`` is ``"bp"``
              (additive basis points, 1.0 = 0.0001), ``"percent"`` (relative,
              5.0 = +5%) or ``"absolute"`` (additive in the target's own quote
              units: volatility-index points or decimal correlation).
            - ``level_change``: ``{"before", "after"}`` stored levels around
              the shock. Present only for ``equity_price`` targets; FX, curve,
              surface and instrument shocks record their size only.

            Sizes are the shock as requested on the operation; delivery
            adjustments (interpolation, recalibration, clamping) are reported
            in ``warnings``. Statement-forecast operations, rate bindings and
            the time roll are not listed. Empty when no market or instrument
            shock was applied.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    @property
    def time_roll(self) -> dict[str, Any] | None:
        """
        Roll-forward report, present only when the scenario contained a
        ``time_roll_forward`` operation.

        Returns
        -------
        dict[str, Any] or None
            Roll details, or ``None`` when the scenario performed no time roll.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the report counters as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            One row with columns ``operations_applied``, ``user_operations``,
            ``expanded_operations``, ``warning_count``, ``as_of_changed``,
            ``all_dirty`` and ``shock_count``.

        Raises
        ------
        ValueError
            If the underlying Arrow record batch cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the report counters as a single-row pandas DataFrame.

        Returns
        -------
        pd.DataFrame
            One row with columns ``operations_applied``, ``user_operations``,
            ``expanded_operations``, ``warning_count``, ``as_of_changed``,
            ``all_dirty`` and ``shock_count`` (number of ``applied_shocks``
            entries).

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> from finstack_quant.scenarios import ScenarioSpec, apply_scenario
        >>> frame = apply_scenario(ScenarioSpec("s", []), MarketContext(), "2025-01-15").report.to_pandas()
        >>> list(frame.columns)[:4]
        ['operations_applied', 'user_operations', 'expanded_operations', 'warning_count']
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the report counters as a single-row ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            One-row Polars DataFrame constructed via the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the report counters as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Zero-copy table built through the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    def _repr_html_(self) -> str | None: ...
    def to_changes_table(self) -> ArrowTable:
        """
        Export the market targets the scenario actually changed as an :class:`~finstack_quant.core.table.ArrowTable`, one row each.

        Returns
        -------
        ArrowTable
            Columns ``kind`` (``curve``, ``volatility_index``,
            ``base_correlation``, ``vol_surface``, ``equity_price``, ``fx``),
            ``id`` (identifier, or ``BASE/QUOTE`` for FX) and ``curve_kind``
            (curve family for ``curve`` rows, else ``None``). Empty, with the
            same columns, when nothing changed.

        Raises
        ------
        ValueError
            If the manifest cannot be serialized into an Arrow table.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> from finstack_quant.scenarios import ScenarioSpec, apply_scenario
        >>> tbl = apply_scenario(ScenarioSpec("s", []), MarketContext(), "2025-01-15").report.to_changes_table()
        >>> tbl.column_names()
        ['kind', 'id', 'curve_kind']
        """
        ...

    def to_shocks_table(self) -> ArrowTable:
        """
        Export the shocks the scenario applied, one row per delivered size, in application order.

        A node shock rebuilt in one step (par-CDS, commodity, volatility-index
        nodes) gives one row per requested node and an instrument shock one row
        per changed inventory index; every other shock gives one row. A curve
        node shock under ``TenorMatchMode.INTERPOLATE`` gives one ``key_rate``
        row per moved curve knot, so the rows show what each pillar received.

        Returns
        -------
        ArrowTable
            Columns ``shock_index`` (position in ``applied_shocks``),
            ``scope`` (``market`` or ``instruments``), ``target_kind``,
            ``target_id`` and ``curve_kind`` (null where not applicable),
            ``instrument_index`` (inventory index of an instrument shock),
            ``shape`` (``uniform``, ``key_rate``, ``nodes``, ``vol_bucket``,
            ``detachment_bucket``), ``time_years`` (knot time of a key-rate
            row on the curve's time axis), ``tenor`` (requested node tenor of
            a ``nodes`` row), ``value`` and ``unit`` (``bp``, ``percent``,
            ``absolute``), and ``level_before`` / ``level_after`` (stored level
            around a scalar price shock). Empty, with the same columns, when
            nothing was applied.

        Raises
        ------
        ValueError
            If a label cannot be encoded or the rows cannot be built into an
            Arrow table.

        Examples
        --------
        >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
        >>> from finstack_quant.scenarios import CurveKind, OperationSpec, ScenarioSpec, apply_scenario
        >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2025-01-15", 0.04, "act_365f"))
        >>> spec = ScenarioSpec("up", [OperationSpec.curve_parallel_bp(CurveKind.DISCOUNT, "USD-OIS", 25.0)])
        >>> [row] = apply_scenario(spec, market, "2025-01-15").report.to_shocks_table().to_records()
        >>> (row["target_id"], row["shape"], row["value"], row["unit"])
        ('USD-OIS', 'uniform', 25.0, 'bp')
        """
        ...

    def to_carry_table(self) -> ArrowTable:
        """
        Export per-instrument carry from the time roll as an :class:`~finstack_quant.core.table.ArrowTable`, one row per instrument.

        Returns
        -------
        ArrowTable
            Columns ``instrument_id``, ``amount`` (carry P&L as a float, in
            the instrument's PV currency, with any cash paid in another
            currency converted at its payment-date FX rate) and ``currency``
            (ISO-4217 code of that PV currency). Empty when the scenario had no
            ``time_roll_forward`` or no instruments were supplied.

        Raises
        ------
        ValueError
            If the carry rows cannot be serialized into an Arrow table.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> from finstack_quant.scenarios import ScenarioSpec, apply_scenario
        >>> tbl = apply_scenario(ScenarioSpec("s", []), MarketContext(), "2025-01-15").report.to_carry_table()
        >>> tbl.column_names()
        ['instrument_id', 'amount', 'currency']
        """
        ...

    def to_warnings_table(self) -> ArrowTable:
        """
        Export the nonfatal warnings as an :class:`~finstack_quant.core.table.ArrowTable`, one row per warning.

        Returns
        -------
        ArrowTable
            Columns ``kind`` (the warning's tag, such as
            ``"unresolved_target"`` or ``"tenor_extrapolated"``), ``target``
            (the identifier the warning is about: the equity, curve, surface,
            statement node or instrument; null when it names no single object)
            and ``message`` (the warning's text), in the order the warnings
            were emitted. Empty when the scenario applied cleanly.

        Raises
        ------
        ValueError
            If the warning rows cannot be serialized into an Arrow table.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario
        >>> spec = ScenarioSpec("s", [OperationSpec.equity_price_pct(["RTY"], -10.0)])
        >>> rows = apply_scenario(spec, MarketContext(), "2025-01-15").report.to_warnings_table().to_pandas()
        >>> rows[["kind", "target"]].values.tolist()
        [['unresolved_target', 'RTY']]
        """
        ...

    def effective_as_of(self, as_of: object) -> datetime.date:
        """
        The valuation date that holds after this scenario.

        A time roll rebases the market, so a re-valuation of the shocked market
        must use the rolled date; a scenario without a roll leaves the date alone.

        Parameters
        ----------
        as_of : object
            Valuation date the scenario was applied at (``datetime.date``,
            ``pd.Timestamp`` or ISO string), returned unchanged without a roll.

        Returns
        -------
        datetime.date
            The roll's new date, else ``as_of``.

        Raises
        ------
        ValueError
            If ``as_of`` is a string that is not ISO-8601.
        TypeError
            If ``as_of`` is not a date-like value.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> from finstack_quant.scenarios import ScenarioSpec, apply_scenario
        >>> report = apply_scenario(ScenarioSpec("s", []), MarketContext(), "2025-01-15").report
        >>> report.effective_as_of("2025-01-15").isoformat()
        '2025-01-15'
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this report to canonical JSON.

        Returns
        -------
        str
            Canonical JSON representation, suitable for a matching
            :meth:`from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ApplicationReport:
        """
        Deserialize an ``ApplicationReport`` from JSON.

        Parameters
        ----------
        json : str
            Canonical payload produced by :meth:`to_json`.

        Returns
        -------
        ApplicationReport
            Validated instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or does not match the serialized
            ``ApplicationReport`` schema.

        Examples
        --------
        >>> from finstack_quant.scenarios import ApplicationReport
        >>> try:
        ...     ApplicationReport.from_json("{}")
        ... except ValueError as exc:
        ...     "missing field" in str(exc)
        True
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

class ApplicationResult(_FactoryOnly):
    """
    Result of applying a scenario: the mutated market, the mutated model (when
    one was supplied), and the application report.

    Returned by :func:`apply_scenario`.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.scenarios import apply_scenario, compose_scenarios
    >>> applied = apply_scenario(compose_scenarios([]), MarketContext(), "2025-01-15")
    >>> (type(applied.market).__name__, applied.model, applied.report.operations_applied)
    ('MarketContext', None, 0)
    """

    @property
    def market(self) -> MarketContext:
        """
        The mutated market context.

        Returns
        -------
        MarketContext
            The market after every scenario effect was applied.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def model(self) -> FinancialModelSpec | None:
        """
        The mutated financial model, or ``None`` when no model was supplied.

        Returns
        -------
        FinancialModelSpec or None
            The mutated financial model when supplied to :func:`apply_scenario`,
            or ``None`` when no model was passed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def instruments(self) -> list[dict[str, Any]] | None:
        """Shocked copies of the supplied instrument inventory.

        Returns
        -------
        list[dict[str, Any]] or None
            Canonical instrument-envelope dicts in input order. Each is the
            form ``apply_scenario(instruments=)`` and ``price_instrument``
            take, so a result feeds the next call with no conversion.
            ``None`` means no inventory was supplied; an empty list stays empty.
            The original Python objects are never mutated.

        Raises
        ------
        ValueError
            If an instrument cannot be serialized to its canonical envelope.
        """
        ...

    @property
    def report(self) -> ApplicationReport:
        """
        What the scenario changed.

        Returns
        -------
        ApplicationReport
            Operation counters, warnings, invalidation metadata, and the
            policy stamp.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the application report counters as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Same columns as :meth:`ApplicationReport.to_arrow`.

        Raises
        ------
        ValueError
            If the underlying Arrow record batch cannot be built.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the application report counters as a single-row pandas DataFrame.

        Returns
        -------
        pd.DataFrame
            Same columns as :meth:`ApplicationReport.to_pandas`.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.

        Examples
        --------
        >>> from finstack_quant.core.market_data import MarketContext
        >>> from finstack_quant.scenarios import ScenarioSpec, apply_scenario
        >>> len(apply_scenario(ScenarioSpec("s", []), MarketContext(), "2025-01-15").to_pandas())
        1
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the application report counters as a single-row ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            One-row Polars DataFrame constructed via the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the application report counters as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Zero-copy table built through the Arrow PyCapsule interface.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """
        Serialize this result to canonical JSON.

        Emits the canonical ``ApplicationEnvelope`` shape, with ``market`` and
        ``model`` as nested objects alongside the canonical ``report`` object.
        The model's nodes retain their declaration order.

        Returns
        -------
        str
            Canonical JSON representation, suitable for a matching
            :meth:`from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ApplicationResult:
        """
        Deserialize an ``ApplicationResult`` from JSON.

        Parameters
        ----------
        json : str
            Canonical ``ApplicationEnvelope`` payload produced by
            :meth:`to_json`; the market, model, and report are rebuilt from it.

        Returns
        -------
        ApplicationResult
            Validated instance reconstructed from the canonical JSON payload.

        Raises
        ------
        ValueError
            If the payload is malformed or does not match the serialized
            ``ApplicationEnvelope`` schema.
        ContractValidationError
            If a nested model repeats a key, lacks a valid schema version, or
            fails model validation.
        ContractLimitExceededError
            If the nested model exceeds the loader's byte or nesting limit.

        Examples
        --------
        >>> from finstack_quant.scenarios import ApplicationResult
        >>> try:
        ...     ApplicationResult.from_json("{}")
        ... except ValueError as exc:
        ...     "missing field" in str(exc)
        True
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

def apply_scenario(
    scenario: ScenarioSpec,
    market: MarketContext,
    as_of: datetime.date | datetime.datetime | pd.Timestamp | str,
    model: FinancialModelSpec | None = None,
    instruments: Sequence[_InstrumentInput] | None = None,
    config: FinstackConfig | None = None,
) -> ApplicationResult:
    """
    Apply a scenario to copied market data and an optional financial model.

    Parameters
    ----------
    scenario : ScenarioSpec
        Scenario to apply. Load JSON text with ``ScenarioSpec.from_json``.
    market : MarketContext
        ``MarketContext``. Never
        mutated; the result carries a modified copy.
    as_of : datetime.date | datetime.datetime | pandas.Timestamp | str
        Valuation date (ISO 8601 accepted).
    model : FinancialModelSpec | None, default None
        Copied financial model; omit for market-only scenarios.
    instruments : Sequence[_InstrumentInput] | None, default None
        Typed instruments (``Bond``, ``CreditDefaultSwap``, ...) or canonical
        instrument-envelope dicts. Required when the scenario contains
        instrument-scoped operations; also used for carry under
        ``time_roll_forward``. Shocked copies are returned as canonical
        instrument-envelope dicts in ``ApplicationResult.instruments``.
    config : FinstackConfig | None, default None
        Library configuration (rounding policy stamped into ``report.meta``);
        ``None`` uses the library default.

    Returns
    -------
    ApplicationResult
        Typed result exposing :attr:`~ApplicationResult.market`,
        :attr:`~ApplicationResult.model` and :attr:`~ApplicationResult.report`.

    Notes
    -----
    No holiday calendar is supplied, so ``time_roll_forward`` in
    ``business_days`` mode adjusts against a weekends-only calendar. Quote
    replay operations use a fresh cached recalibration provider.

    Raises
    ------
    TypeError
        If ``scenario`` is not a ``ScenarioSpec``.
    ValueError
        If an input fails to parse or validate (including an identifier with
        leading or trailing whitespace), the scenario contains
        instrument-scoped operations and ``instruments`` is ``None``, a
        statement operation or rate binding has no model, or a forecast shock
        targets a node with no explicit forecast value and no forecast spec.
        These are raised before the market is changed.
    KeyError
        If the scenario references curves, surfaces, statement nodes,
        rate-binding curves, tenors or instruments that do not exist. An
        equity id or instrument filter that resolves to nothing is not an
        error: it is an ``unresolved_target`` warning and is not counted.
    RuntimeError
        If the engine fails internally.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.scenarios import apply_scenario, compose_scenarios
    >>> from finstack_quant.statements import FinancialModelSpec
    >>> model = FinancialModelSpec.from_json(
    ...     '{"schema_version":1,"id":"m","periods":{"calendar": "gregorian", "periods": ['
    ...     '{"id":"2025Q1","start":"2025-01-01","end":"2025-04-01",'
    ...     '"is_actual":false}]},"nodes":{"x":{"node_id":"x","node_type":"value",'
    ...     '"value_type":{"type":"scalar"}}}}'
    ... )
    >>> applied = apply_scenario(compose_scenarios([]), MarketContext(), "2025-01-15", model)
    >>> applied.report.operations_applied
    0
    """
    ...
