"""Model one eligible coupon election.

>>> from finstack_quant.models.credit import CreditState, ToggleExerciseModel
>>> state = CreditState({"type": "feature", "variable": "leverage", "value": 0.8, "basis": "issuer debt / assets"})
>>> ToggleExerciseModel.threshold("leverage", 0.7, "above").should_pik(state)
True
"""

from __future__ import annotations

from typing import Any, Literal

import pandas
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.models import CreditState as _CreditStateParams, EquityComparisonParams, EquityDecision
from finstack_quant.core.table import ArrowTable

class CreditState:
    """One checked feature observation or both contractual alternatives on one monetary basis.

    Examples
    --------
    >>> from finstack_quant.models.credit import CreditState
    >>> s = CreditState({
    ...     "type": "equity_comparison",
    ...     "asset_value": 104.0,
    ...     "debt": 100.0,
    ...     "cash_outflow": 5.0,
    ...     "pik_addition": 3.0,
    ... })
    >>> CreditState.from_json(s.to_json()).to_json() == s.to_json()
    True
    """

    def __init__(self, params: _CreditStateParams) -> None:
        """Check and store one coupon observation.

        Parameters
        ----------
        params : CreditState
            A tagged ``feature`` record with a nonempty definition in ``basis``,
            observed ``value`` and ``variable`` of ``hazard_rate`` (annual decimal),
            ``leverage`` (debt divided by assets) or ``distance_to_default``
            (signed, with measure and horizon identified by the caller).
            An ``equity_comparison`` record supplies positive ``asset_value``
            and ``debt`` and nonnegative ``cash_outflow`` and ``pik_addition``.

        Raises
        ------
        ValueError
            If fields are missing or unexpected, the feature lacks a basis,
            an amount is invalid, or a hazard or leverage level is negative.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this state to canonical JSON.

        Returns
        -------
        str
            JSON string.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CreditState:
        """
        Deserialize a `CreditState` from JSON produced by :meth:`to_json`.

        Completes the wire round-trip, which is also what makes this type
        picklable.

        Parameters
        ----------
        json : str
            Canonical JSON produced by :meth:`to_json`.

        Returns
        -------
        CreditState
            Validated state reconstructed from the canonical JSON payload.

        Examples
        --------
        >>> from finstack_quant.models.credit import CreditState
        >>> state = CreditState({
        ...     "type": "feature",
        ...     "variable": "leverage",
        ...     "value": 0.8,
        ...     "basis": "issuer debt / assets",
        ... })
        >>> CreditState.from_json(state.to_json()).to_json() == state.to_json()
        True

        Raises
        ------
        ValueError
            If ``json`` is malformed or does not match the serialized schema.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export the observed credit state as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-row table with the canonical state fields as columns.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export the observed credit state as a single-row pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Single-row frame with the canonical state fields as columns.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export the observed credit state as a single-row Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Single-row frame with the canonical state fields as columns.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export the observed credit state as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Single-row table with the canonical state fields as columns.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the result cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...

class ToggleExerciseModel(_FactoryOnly):
    """
    Exercise model for PIK/cash toggle and similar embedded options.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.models.credit import ToggleExerciseModel
    >>> model = ToggleExerciseModel.threshold("leverage", 5.0, "above")
    >>> json.loads(model.to_json())["threshold"]["state_variable"]
    'leverage'

    """

    @staticmethod
    def threshold(
        variable: str,
        threshold: float,
        direction: Literal["above", "below"],
    ) -> ToggleExerciseModel:
        """
        Create a threshold exercise rule on a credit-state variable.

        Parameters
        ----------
        variable : str
            State variable name (e.g. ``"leverage"``, ``"distance_to_default"``).
        threshold : float
            Threshold value triggering exercise.
        direction : str
            ``"above"`` or ``"below"`` — exercise when the variable is above or
            below the threshold.

        Returns
        -------
        ToggleExerciseModel
            Threshold exercise specification.

        Raises
        ------
        ValueError
            If ``variable`` or ``direction`` is not recognized (the message
            lists the accepted labels), or ``threshold`` is non-finite.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.models.credit import ToggleExerciseModel
        >>> model = ToggleExerciseModel.threshold("leverage", 5.0, "above")
        >>> json.loads(model.to_json())["threshold"]["direction"]
        'above'

        """
        ...

    @staticmethod
    def equity_comparison(params: EquityComparisonParams) -> ToggleExerciseModel:
        """Build a paired equity comparison for one eligible coupon.

        Parameters
        ----------
        params : EquityComparisonParams
            Supply positive integer ``paths``, ``steps``, and ``work_budget``,
            positive ``horizon`` in years, annual decimal ``asset_vol`` and
            continuously compounded ``risk_free_rate``. Supply ``seed`` and
            ``stream`` as unsigned 64-bit decimal strings.

        Returns
        -------
        ToggleExerciseModel
            A discretely monitored GBM rule using common draws in path-major order.

        Raises
        ------
        ValueError
            If controls are missing, invalid or non-finite, volatility is
            negative, paths times steps exceeds the work budget, or the
            time grid exceeds 512,000,000 bytes.

        Examples
        --------
        >>> from finstack_quant.models.credit import ToggleExerciseModel
        >>> rule = ToggleExerciseModel.equity_comparison({
        ...     "paths": 32,
        ...     "steps": 4,
        ...     "work_budget": 128,
        ...     "horizon": 1.0,
        ...     "asset_vol": 0.2,
        ...     "risk_free_rate": 0.03,
        ...     "seed": "42",
        ...     "stream": "7",
        ... })
        >>> rule.kind
        'equity_comparison'
        """
        ...

    def compare_equity(self, state: CreditState) -> EquityDecision:
        """Measure the difference in terminal equity between the two actions.

        Parameters
        ----------
        state : CreditState
            Both eligible coupon actions and positive firm assets and modeled debt.

        Returns
        -------
        EquityDecision
            Election, undiscounted mean PIK minus cash equity in the supplied
            currency, origin breach flags and exact replay controls.

        Raises
        ------
        ValueError
            If the rule or state is incompatible or a required amount is unresolved.
        RuntimeError
            If grid construction, accumulation or normal generation fails.
        """
        ...

    @staticmethod
    def stochastic(variable: str, intercept: float, sensitivity: float) -> ToggleExerciseModel:
        """
        Stochastic rule: PIK with probability ``logistic(intercept + sensitivity * x)``.

        Parameters
        ----------
        variable : str
            Credit-state variable ``x`` observed: ``"hazard_rate"``,
            ``"distance_to_default"`` or ``"leverage"``.
        intercept : float
            Logit intercept.
        sensitivity : float
            Logit slope per unit of the variable.

        Returns
        -------
        ToggleExerciseModel
            Rule with ``kind == "stochastic"``.

        Raises
        ------
        ValueError
            For an unknown variable string, or a non-finite intercept or
            sensitivity.

        Examples
        --------
        >>> from finstack_quant.models.credit import ToggleExerciseModel
        >>> ToggleExerciseModel.stochastic("leverage", -2.0, 0.5).kind
        'stochastic'
        """
        ...

    def should_pik(self, state: CreditState, u: float | None = None) -> bool:
        """Determine the single-coupon election, with cash on exact ties.

        Parameters
        ----------
        state : CreditState
            Observed feature on its named basis or the two eligible actions.
        u : float, optional
            Required uniform in ``[0, 1)`` for the stochastic rule. Threshold
            rules ignore it. Omit it for an equity comparison.

        Returns
        -------
        bool
            True when the issuer elects PIK under this model.

        Raises
        ------
        TypeError
            If a supplied draw is a Boolean or lacks a real numeric value.
        ValueError
            If the observation, draw or required arithmetic is invalid.
        RuntimeError
            If grid construction, accumulation or normal generation fails.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ToggleExerciseModel:
        """
        Deserialize a toggle exercise model from JSON.

        Parameters
        ----------
        json : str
            Canonical JSON payload.

        Returns
        -------
        ToggleExerciseModel
            Parsed model.

        Raises
        ------
        ValueError
            If the payload is malformed or the equity comparison settings have
            fewer than one path, negative volatility, a nonpositive horizon,
            or a non-finite rate, volatility or horizon.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.models.credit import ToggleExerciseModel
        >>> model = ToggleExerciseModel.threshold("leverage", 5.0, "above")
        >>> restored = ToggleExerciseModel.from_json(model.to_json())
        >>> json.loads(restored.to_json())["threshold"]["threshold"]
        5.0

        """
        ...

    def to_json(self) -> str:
        """
        Serialize this exercise model to canonical JSON.

        Returns
        -------
        str
            JSON string.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def kind(self) -> str:
        """
        Which exercise rule this model carries.

        Returns
        -------
        str
            One of ``"threshold"``, ``"stochastic"`` or ``"equity_comparison"`` —
            the canonical serde tag, so it also names the single key in the
            ``to_json`` payload.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def params(self) -> Any:
        """
        Parameters of the active rule, in canonical JSON form.

        Returns
        -------
        Any
            Mapping whose keys depend on ``kind``: ``state_variable`` /
            ``threshold`` / ``direction`` for a threshold rule,
            ``state_variable`` / ``intercept`` / ``sensitivity`` for a
            stochastic one, and the paired simulation controls for equity comparison.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...
