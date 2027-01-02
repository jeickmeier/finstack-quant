"""Stub declarations mirroring ``finstack-quant-py/src/bindings/scenarios/spec.rs``."""

from __future__ import annotations

import datetime
from collections.abc import Callable
from typing import Any, Literal
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.scenarios._operation_spec.spec import OperationSpec

class ScenarioSpec:
    """
    Validated scenario specification executed by the scenario engine.

    Parameters
    ----------
    id : str
        Stable scenario identifier used for lookup and serialization.
    operations : list[OperationSpec]
        Ordered operations applied by the scenario engine.
    name : str, optional
        Human-readable scenario name.
    description : str, optional
        Human-readable explanation of the scenario.
    priority : int, optional
        Signed 32-bit composition priority. Lower values execute first. ``None`` uses the
        Rust ``ScenarioSpec`` default (``0``).
    resolution_mode : {"most_specific_wins", "cumulative"}, optional
        Hierarchy conflict policy. ``None`` uses the Rust default
        (``"most_specific_wins"``).

    Raises
    ------
    ValueError
        If the resolution mode or resulting scenario is invalid.
    TypeError
        If ``priority`` is Boolean or another non-integer.
    OverflowError
        If ``priority`` cannot fit in a signed 32-bit integer.

    Examples
    --------
    >>> from finstack_quant.scenarios import CurveKind, OperationSpec, ScenarioSpec
    >>> operation = OperationSpec.curve_parallel_bp(CurveKind.DISCOUNT, "USD-OIS", 25.0)
    >>> spec = ScenarioSpec("rates_up", [operation])
    >>> spec.id
    'rates_up'
    >>> spec == ScenarioSpec.from_json(spec.to_json())
    True
    >>> from finstack_quant.scenarios import compose_scenarios
    >>> compose_scenarios("rates_up+rates_next", [spec, ScenarioSpec("rates_next", [operation])]).id
    'rates_up+rates_next'
    """

    def __init__(
        self,
        id: str,
        operations: list[OperationSpec],
        name: str | None = None,
        description: str | None = None,
        priority: int | None = None,
        resolution_mode: Literal["most_specific_wins", "cumulative"] | None = None,
    ) -> None: ...
    @staticmethod
    def from_json(json: str) -> ScenarioSpec:
        """Deserialize and validate canonical scenario JSON.

        Parameters
        ----------
        json : str
            JSON object matching the Rust ``ScenarioSpec`` serde contract.

        Returns
        -------
        ScenarioSpec
            Validated typed scenario specification.

        Raises
        ------
        ValueError
            If JSON parsing or scenario validation fails.

        Examples
        --------
        >>> from finstack_quant.scenarios import ScenarioSpec
        >>> ScenarioSpec.from_json('{"id":"typed","operations":[]}').id
        'typed'
        """
        ...

    def specification_id(self) -> str:
        """Identify validated authored instructions independently of any opening market.

        Returns
        -------
        str
            Versioned c2 SHA-256 digest including the executable operation order.

        Raises
        ------
        ValueError
            If the instructions fail validation or canonical encoding.
        """
        ...

    def to_json(self) -> str:
        """Return compact JSON matching the canonical Rust serde contract.

        Returns
        -------
        str
            Canonical scenario JSON.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def template_lineage(self) -> list[dict[str, Any]]:
        """Inspect the admitted template blocks in authored operation order.

        Returns
        -------
        list[dict[str, Any]]
            Each block carries its template ID, schema, classification, canonical
            version, document digest, ordered components, zero-based operation
            start and effective role bindings. Empty for an ordinary scenario.

        Raises
        ------
        ValueError
            If a lineage block cannot be serialized.
        """
        ...

    def requires_instruments(self) -> bool:
        """Whether applying this scenario needs instruments in the execution context.

        Returns
        -------
        bool
            ``True`` when any operation is instrument-scoped or a
            ``time_roll_forward`` (which reads instruments for carry).

        Raises
        ------
        None
            This method does not raise.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec
        >>> ScenarioSpec(
        ...     "roll",
        ...     [
        ...         OperationSpec.time_roll_forward(
        ...             "1M",
        ...             True,
        ...             "weekends_only_modified_following",
        ...             {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
        ...         )
        ...     ],
        ... ).requires_instruments()
        True
        """
        ...

    def mutates_instruments(self) -> bool:
        """Whether applying this scenario can replace or mutate instruments.

        Returns
        -------
        bool
            ``True`` for instrument price, spread, or structured-credit
            correlation shocks; ``False`` for market-only scenarios and time
            rolls. ``apply_scenario*`` raise ``ValueError`` when this is
            ``True`` and no ``instruments`` are supplied.

        Raises
        ------
        None
            This method does not raise.

        Examples
        --------
        >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec
        >>> ScenarioSpec(
        ...     "roll",
        ...     [
        ...         OperationSpec.time_roll_forward(
        ...             "1M",
        ...             True,
        ...             "weekends_only_modified_following",
        ...             {"fixings": "project", "volatility": "preserve", "carry": False, "hazard_rolls": []},
        ...         )
        ...     ],
        ... ).mutates_instruments()
        False
        """
        ...

    def retarget(self, bindings: dict[str, str]) -> ScenarioSpec:
        """Bind this scenario's market-data identifiers to your market's identifiers.

        Built-in stress templates name placeholder targets such as ``USD-SOFR``,
        ``USD-HY``, ``SPX`` and ``SPX_VOL``. This returns a copy with every
        market-data identifier found in ``bindings`` replaced: curve IDs, the
        ``discount_curve_id`` of rate and credit shocks, commodity curve,
        volatility index, base-correlation and volatility-surface IDs, equity
        IDs and the curve of a rate binding. FX currency pairs, statement node
        IDs, instrument attributes and types, and hierarchy targets are
        unchanged, as are the scenario ID, name, description, priority and
        resolution mode.

        Parameters
        ----------
        bindings : dict[str, str]
            Identifier used in this scenario mapped to the identifier of the
            object in your market. Several placeholders may map to one market
            identifier; each shock then applies to it in turn. A key that names
            nothing in this scenario is ignored, so one dict can bind every
            component of a template. Identifiers without a binding are
            retained. Missing active market and instrument targets abort
            application, including unbound equity or attribute targets.

        Returns
        -------
        ScenarioSpec
            The retargeted, validated scenario.

        Raises
        ------
        ValueError
            If the retargeted scenario fails validation, for example when a
            binding maps to a blank identifier.

        Examples
        --------
        >>> from finstack_quant.scenarios import build_template_component
        >>> rates = build_template_component("rate_shock_2022", "rate_shock_2022_rates")
        >>> bound = rates.retarget({"USD-SOFR": "USD-OIS"})
        >>> import json
        >>> [json.loads(op.to_json())["curve_id"] for op in bound.operations]
        ['USD-OIS']
        """
        ...

    def to_operations_table(self) -> ArrowTable:
        """Export the scenario's operations as a table, in application order.

        One row per operation, except a node operation (``curve_node_bp`` and
        the other ``*_node_*`` kinds), which gives one row per requested node.

        Returns
        -------
        ArrowTable
            Columns ``step`` (one-based position in ``operations``), ``kind``
            (the operation's wire kind), ``target`` (curve, surface, statement
            node or volatility-index id; price ids joined by ``", "``;
            ``key=value`` attribute filters or instrument types; ``BASE/QUOTE``
            for FX; the hierarchy path joined by ``/``; the curve of a rate
            binding; the roll period; null for a structured-credit correlation
            or assumption change), ``curve_kind``, ``discount_curve_id`` (the
            curve a par-CDS refit solves on), ``tenor`` (node tenor of a node
            operation), ``value`` and ``unit`` (``bp``, ``percent`` or
            ``absolute`` as in :meth:`ApplicationReport.to_shocks_table`:
            volatility-index points, decimal correlation or a statement value;
            both null for a rate binding, a time roll or a structured-credit
            assumption change). Monetary assignments carry exact decimal text
            in ``amount`` and an ISO code in ``currency`` with a null numeric
            ``value``. Other rows leave ``amount`` and ``currency`` null.

        Raises
        ------
        ValueError
            If an operation cannot be serialized or the rows cannot be built
            into an Arrow table.

        Examples
        --------
        >>> from finstack_quant.scenarios import CurveKind, OperationSpec, ScenarioSpec, TenorMatchMode
        >>> spec = ScenarioSpec(
        ...     "twist",
        ...     [
        ...         OperationSpec.curve_parallel_bp(CurveKind.DISCOUNT, "USD-OIS", 25.0),
        ...         OperationSpec.curve_node_bp(
        ...             CurveKind.DISCOUNT, "USD-OIS", [("2Y", -10.0), ("10Y", 15.0)], TenorMatchMode.INTERPOLATE
        ...         ),
        ...     ],
        ... )
        >>> [(row["step"], row["kind"], row["tenor"], row["value"]) for row in spec.to_operations_table().to_records()]
        [(1, 'curve_parallel_bp', None, 25.0), (2, 'curve_node_bp', '2Y', -10.0), (2, 'curve_node_bp', '10Y', 15.0)]
        """
        ...

    def __eq__(self, other: object) -> bool:
        """Structural equality on every field (id, operations, priority, modes).

        Parameters
        ----------
        other : object
            Value to compare; non-``ScenarioSpec`` values compare unequal.

        Returns
        -------
        bool
            ``True`` when both specs serialize identically.

        Raises
        ------
        None
            This method does not raise.
        """
        ...

    @property
    def id(self) -> str:
        """Return the stable scenario identifier.

        Returns
        -------
        str
            Identifier used for lookup and serialization.

        Raises
        ------
        None
            This property does not raise.
        """
        ...
    @property
    def name(self) -> str | None:
        """Return the optional human-readable scenario name.

        Returns
        -------
        str or None
            Display name, or ``None`` when absent.

        Raises
        ------
        None
            This property does not raise.
        """
        ...
    @property
    def description(self) -> str | None:
        """Return the optional human-readable scenario explanation.

        Returns
        -------
        str or None
            Scenario description, or ``None`` when absent.

        Raises
        ------
        None
            This property does not raise.
        """
        ...
    @property
    def operations(self) -> list[OperationSpec]:
        """Return independent typed operations in execution order.

        Returns
        -------
        list[OperationSpec]
            Ordered operations applied by the scenario engine.

        Raises
        ------
        None
            This property does not raise.
        """
        ...
    @property
    def priority(self) -> int:
        """Return the scenario composition priority.

        Returns
        -------
        int
            Priority where lower values execute first.

        Raises
        ------
        None
            This property does not raise.
        """
        ...
    @property
    def resolution_mode(self) -> Literal["most_specific_wins", "cumulative"]:
        """Return the canonical hierarchy conflict policy.

        Returns
        -------
        {"most_specific_wins", "cumulative"}
            Policy used when targeted operations overlap.

        Raises
        ------
        None
            This property does not raise.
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

class TemplateMetadata(_FactoryOnly):
    """
    Discovery metadata for one stylized event-inspired scenario template.

    Examples
    --------
    >>> from finstack_quant.scenarios import list_builtin_template_metadata
    >>> list_builtin_template_metadata()[0].id
    'gfc_2008'
    """

    @property
    def id(self) -> str:
        """Return the stable built-in template identifier.

        Returns
        -------
        str
            Identifier accepted by template build functions.

        Raises
        ------
        None
            This property does not raise.
        """
        ...
    @property
    def name(self) -> str:
        """Return the human-readable template name.

        Returns
        -------
        str
            Display name from the embedded registry.

        Raises
        ------
        None
            This property does not raise.
        """
        ...
    @property
    def description(self) -> str:
        """Return the historical event and modeled-effects description.

        Returns
        -------
        str
            Narrative description from the embedded registry.

        Raises
        ------
        None
            This property does not raise.
        """
        ...
    @property
    def classification(self) -> str:
        """Identify the evidence behind the template shocks.

        Returns
        -------
        str
            The label "stylized_event_inspired" identifies a hypothetical
            stress whose magnitudes carry no empirical probability estimate.

        Raises
        ------
        ValueError
            If the classification cannot be serialized.
        """
        ...
    @property
    def event_date(self) -> datetime.date:
        """Return the primary historical event date.

        Returns
        -------
        datetime.date
            Date of the modeled market dislocation.

        Raises
        ------
        None
            This property does not raise.
        """
        ...
    @property
    def asset_classes(self) -> list[str]:
        """Return canonical affected asset-class labels.

        Returns
        -------
        list[str]
            Labels drawn from rates, credit, equity, fx, volatility, and commodity.

        Raises
        ------
        None
            This property does not raise.
        """
        ...
    @property
    def tags(self) -> list[str]:
        """Return freeform discovery tags.

        Returns
        -------
        list[str]
            Tags in embedded registry order.

        Raises
        ------
        None
            This property does not raise.
        """
        ...
    @property
    def severity(self) -> Literal["mild", "moderate", "severe"]:
        """Return the canonical scenario severity label.

        Returns
        -------
        {"mild", "moderate", "severe"}
            Discovery severity assigned by the template registry.

        Raises
        ------
        None
            This property does not raise.
        """
        ...
    @property
    def components(self) -> list[str]:
        """Return component identifiers in deterministic build order.

        Returns
        -------
        list[str]
            IDs accepted by :func:`build_template_component`.

        Raises
        ------
        None
            This property does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool:
        """Structural equality on every metadata field.

        Parameters
        ----------
        other : object
            Value to compare; non-``TemplateMetadata`` values compare unequal.

        Returns
        -------
        bool
            ``True`` when both values serialize identically.

        Raises
        ------
        None
            This method does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> TemplateMetadata:
        """Deserialize template metadata from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical metadata JSON produced by :meth:`to_json`.

        Returns
        -------
        TemplateMetadata
            Typed metadata reconstructed from the wire representation.

        Raises
        ------
        ValueError
            If ``json`` is malformed or incompatible with the metadata schema.

        Examples
        --------
        >>> from finstack_quant.scenarios import TemplateMetadata, list_builtin_template_metadata
        >>> original = list_builtin_template_metadata()[0]
        >>> TemplateMetadata.from_json(original.to_json()).id == original.id
        True
        """
        ...

    def to_json(self) -> str:
        """Return compact JSON matching the canonical Rust serde contract.

        Returns
        -------
        str
            Canonical template-metadata JSON.

        Raises
        ------
        ValueError
            If serialization fails.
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

class ScenarioValidationReport(_FactoryOnly):
    """Structural scenario diagnostics produced without applying shocks.

    Examples
    --------
    >>> from finstack_quant.scenarios import validate_scenario_spec_json
    >>> report = validate_scenario_spec_json('{"id":"base","operations":[]}')
    >>> (report.valid, report.operation_count, report.errors)
    (True, 0, [])
    """

    @property
    def valid(self) -> bool:
        """Whether every structural check passed.

        Returns
        -------
        bool
            Whether every structural check passed.

        Notes
        -----
        This accessor reads the stored result and does not raise.
        """
        ...

    @property
    def errors(self) -> list[str]:
        """Diagnostic errors in specification and operation order.

        Returns
        -------
        list[str]
            Diagnostic errors in specification and operation order.

        Notes
        -----
        This accessor reads the stored result and does not raise.
        """
        ...

    @property
    def requires_instruments(self) -> bool:
        """Whether an operation needs an instrument inventory.

        Returns
        -------
        bool
            Whether an operation needs an instrument inventory.

        Notes
        -----
        This accessor reads the stored result and does not raise.
        """
        ...

    @property
    def mutates_instruments(self) -> bool:
        """Whether applying an operation can modify the instruments.

        Returns
        -------
        bool
            Whether applying an operation can modify the instruments.

        Notes
        -----
        This accessor reads the stored result and does not raise.
        """
        ...

    @property
    def operation_count(self) -> int:
        """Number of operations submitted for validation.

        Returns
        -------
        int
            Number of operations submitted for validation.

        Notes
        -----
        This accessor reads the stored result and does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ScenarioValidationReport:
        """Decode a stored structural validation report.

        Parameters
        ----------
        json : str
            Canonical JSON produced by ``to_json``. Unknown fields are rejected.

        Returns
        -------
        ScenarioValidationReport
            A report retaining the validity flag, ordered diagnostics and operation metadata.

        Raises
        ------
        ValueError
            If the document is malformed or does not match the report schema.

        Examples
        --------
        >>> from finstack_quant.scenarios import ScenarioValidationReport, validate_scenario_spec_json
        >>> report = validate_scenario_spec_json('{"id":"base","operations":[]}')
        >>> ScenarioValidationReport.from_json(report.to_json()) == report
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize the stored validation diagnostics.

        Returns
        -------
        str
            Compact canonical JSON accepted by ``from_json``.

        Raises
        ------
        ValueError
            If the report cannot be serialized.
        """
        ...

    def __eq__(self, other: object) -> bool:
        """Compare two validation reports for field-wise equality.

        Parameters
        ----------
        other : object
            Object to compare against.

        Returns
        -------
        bool
            ``True`` when ``other`` is a ``ScenarioValidationReport`` with identical fields.
        """
        ...

    def __reduce__(self) -> tuple[Callable[[str], ScenarioValidationReport], tuple[str]]:
        """Reconstruct this report through its canonical JSON representation.

        Returns
        -------
        tuple[Callable[[str], ScenarioValidationReport], tuple[str]]
            The report's JSON loader and its single encoded argument.

        Raises
        ------
        ValueError
            If the report cannot be serialized.
        """
        ...
