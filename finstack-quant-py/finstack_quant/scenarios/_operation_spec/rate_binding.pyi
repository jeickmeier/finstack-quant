"""Bind a resolved curve interval to a scalar forecast assumption.

>>> from finstack_quant.scenarios import RateBindingSpec
>>> from finstack_quant.core.dates import DayCount
>>> source = {"kind": "discount", "curve_id": "USD-OIS"}
>>> RateBindingSpec("r", source, "2025-01-01", "2026-01-01", "simple", DayCount.ACT_360).validate()
"""

from __future__ import annotations

from datetime import date
from finstack_quant._wire.scenarios import RateSource
from finstack_quant.core.dates import DayCount, DayCountContext
from finstack_quant.core.math import Compounding

class RateBindingSpec:
    """Assign one annual decimal curve rate to every stored forecast input.

    Examples
    --------
    >>> from finstack_quant.core.dates import DayCount
    >>> from finstack_quant.core.math import Compounding
    >>> from finstack_quant.scenarios import RateBindingSpec
    >>> source = {"kind": "discount", "curve_id": "USD-OIS"}
    >>> spec = RateBindingSpec("r", source, "2025-01-01", "2030-01-01", Compounding.continuous(), DayCount.ACT_365F)
    >>> (spec.source["curve_id"], spec.end.year, str(spec.compounding))
    ('USD-OIS', 2030, 'continuous')
    >>> spec == RateBindingSpec("r", source, "2025-01-01", "2030-01-01", "continuous", DayCount.ACT_365F)
    True
    """

    def __init__(
        self,
        node_id: str,
        source: RateSource,
        start: date | str,
        end: date | str,
        compounding: Compounding | str,
        day_count: DayCount,
        context: DayCountContext | None = None,
    ) -> None:
        """Specify the dated interval and basis for a scalar forecast quote.

        Parameters
        ----------
        node_id : str
            Exact scalar node identifier with at least one stored nonactual value.
        source : RateSource
            Discount or projection mapping with a curve_id and, for projection,
            the contractual index_id. The curve clock governs endpoint factors.
        start : date or str
            Resolved start date or ISO date string with no adjustment.
        end : date or str
            Resolved end date or ISO date string strictly after start.
        compounding : Compounding or str
            Annual quote basis, such as "simple", "continuous" or "periodic(2)".
        day_count : DayCount
            Output accrual convention preserving the source accumulation.
        context : DayCountContext, optional
            Calendar, coupon or termination context when required. Defaults to empty.

        Raises
        ------
        ValueError
            If the typed source, date or compounding label cannot be parsed.
        TypeError
            If the date or convention has an unsupported Python type.
        """
        ...

    def validate(self) -> None:
        """Check identifiers, dates and quote accrual without a market.

        Raises
        ------
        ValueError
            If a field is invalid or accrual is nonpositive.
        KeyError
            If a named output calendar is unknown.

        Examples
        --------
        >>> from finstack_quant.core.dates import DayCount
        >>> from finstack_quant.scenarios import RateBindingSpec
        >>> source = {"kind": "discount", "curve_id": "USD-OIS"}
        >>> RateBindingSpec("r", source, "2025-01-01", "2026-01-01", "simple", DayCount.ACT_360).validate() is None
        True
        """
        ...

    def __eq__(self, other: object) -> bool:
        """
        Structural equality on every field.

        Parameters
        ----------
        other : object
            Value to compare; non-``RateBindingSpec`` values compare unequal.

        Returns
        -------
        bool
            ``True`` when both bindings serialize identically.

        Raises
        ------
        None
            This method does not raise.
        """
        ...

    @property
    def node_id(self) -> str:
        """
        Statement rate node identifier.

        Returns
        -------
        str
            Node ID string.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def source(self) -> RateSource:
        """Read the elected evaluator role.

        Returns
        -------
        RateSource
            Curve and any index identity in canonical wire form.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def start(self) -> date:
        """Read the interval start.

        Returns
        -------
        date
            Resolved initial factor date.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def end(self) -> date:
        """Read the interval end.

        Returns
        -------
        date
            Resolved final factor date.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def compounding(self) -> Compounding:
        """Read the annualized quote convention.

        Returns
        -------
        Compounding
            Simple, continuous or periodic compounding.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def day_count(self) -> DayCount:
        """Read the output accrual basis.

        Returns
        -------
        DayCount
            Day count for the quoted interval.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def context(self) -> DayCountContext:
        """Read the output convention context.

        Returns
        -------
        DayCountContext
            Calendar and coupon settings for accrual.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize this rate binding to a JSON string.

        Returns
        -------
        str
            JSON-serialized ``RateBindingSpec``.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> RateBindingSpec:
        """
        Deserialize a ``RateBindingSpec`` from JSON.

        Parameters
        ----------
        json : str
            JSON string produced by ``to_json``.

        Returns
        -------
        RateBindingSpec
            Parsed rate binding specification. Call ``validate()`` to check
            identifiers, interval and quote convention; ``from_json`` performs serde
            decoding only.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not match the wire schema.

        Examples
        --------
        >>> from finstack_quant.scenarios import RateBindingSpec
        >>> spec = RateBindingSpec.from_json(
        ...     '{"node_id":"node_1","source":{"kind":"discount","curve_id":"USD-OIS"},'
        ...     '"start":"2025-01-01","end":"2030-01-01","compounding":"continuous","day_count":"act_365f"}'
        ... )
        >>> spec.end.year
        2030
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
