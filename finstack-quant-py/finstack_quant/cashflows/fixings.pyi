"""Raw coupon observations and deterministic fixing materialization.

Examples
--------
>>> from finstack_quant.cashflows.fixings import ProjectedFixing
>>> ProjectedFixing("USD-SOFR", "2025-01-03", 0.03, "2025-01-02", "USD-OIS").value
0.03
"""

from __future__ import annotations

import datetime

from finstack_quant.core.market_data import MarketContext

__all__ = ["ProjectedFixing", "materialize_fixings"]

class ProjectedFixing:
    """Raw observation used by coupon projection before contractual adjustments.

    Examples
    --------
    >>> from finstack_quant.cashflows.fixings import ProjectedFixing
    >>> observation = ProjectedFixing("USD-SOFR", "2025-01-03", 0.03, "2025-01-02", "USD-OIS")
    >>> observation.index_id, str(observation.date), observation.value
    ('USD-SOFR', '2025-01-03', 0.03)
    """

    def __init__(
        self, index_id: str, date: datetime.date | str, value: float, as_of: datetime.date | str, source: str
    ) -> None:
        """Construct an observation retained in schedule metadata.

        Parameters
        ----------
        index_id : str
            Unprefixed contractual benchmark identifier, including the tenor of a CMS index
            or the quote orientation of an FX reset series.
        date : datetime.date or str
            Contractual observation date after fixing-calendar adjustments.
        value : float
            Raw annualized decimal index rate before spread, gearing, caps and
            floors, or quote currency per base currency for FX observations.
        as_of : datetime.date or str
            Opening valuation date of the pre-roll projection.
        source : str
            Exact nonempty projection source identifier.

        Raises
        ------
        ValueError
            If a date or identifier is invalid, the value is nonfinite, or an FX quote is not positive.
        """
        ...

    @property
    def index_id(self) -> str:
        """Return the unprefixed observation index and quote orientation.

        Returns
        -------
        str
            Stored identifier; no market lookup is performed.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def date(self) -> datetime.date:
        """Return the contractual observation date.

        Returns
        -------
        datetime.date
            Calendar-adjusted date at which the raw index observation is fixed.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def as_of(self) -> datetime.date:
        """Return the valuation date on which the projection was frozen.

        Returns
        -------
        datetime.date
            Opening information date of the pre-roll projection.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def source(self) -> str:
        """Identify the selected model projection source.

        Returns
        -------
        str
            Owner-supplied source identifier for this hypothetical quote.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def value(self) -> float:
        """Return the raw rate or FX quote before coupon transformations.

        Returns
        -------
        float
            Annualized decimal index rate or oriented positive FX quote.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """Serialize one raw fixing observation for replay.

        Returns
        -------
        str
            Compact JSON with the observation index, contractual observation
            date, source, opening date and raw decimal rate or oriented FX quote.

        Raises
        ------
        ValueError
            If the raw value is non-finite.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ProjectedFixing:
        """Read one raw fixing observation from its canonical JSON form.

        Parameters
        ----------
        json : str
            Object with the unprefixed index identifier, observation date, and raw
            rate or FX quote, with the opening date and source identifier.

        Returns
        -------
        ProjectedFixing
            A checked raw projection for later materialization.

        Raises
        ------
        ValueError
            If JSON is malformed, the date or value cannot be decoded, or
            the object carries an unknown field.

        Examples
        --------
        >>> from finstack_quant.cashflows.fixings import ProjectedFixing
        >>> observation = ProjectedFixing("USD-SOFR", "2025-01-03", 0.03, "2025-01-02", "USD-OIS")
        >>> ProjectedFixing.from_json(observation.to_json()).value
        0.03
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the pickle reconstruction callable and its wire input.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's ``from_json`` function and a tuple holding the serialized value.

        Raises
        ------
        ValueError
            If the raw value is non-finite.
        """
        ...

def materialize_fixings(
    market: MarketContext,
    required: list[tuple[str, datetime.date | str]],
    projections: list[ProjectedFixing],
) -> MarketContext:
    """Materialize selected hypothetical observations in an independent market.

    Parameters
    ----------
    market : MarketContext
        Frozen pre-roll market with a configured fixing series for each index.
    required : list of tuples
        Unprefixed index identifiers paired with exact contractual observation dates.
        The caller selects the keys eligible under its information policy.
    projections : list of ProjectedFixing
        Raw pre-roll quotes for required observations. Existing exact observations
        can satisfy requirements without a projection.

    Returns
    -------
    MarketContext
        Independent market retaining hypothetical rows separately from published observations.

    Raises
    ------
    ValueError
        If identifiers or dates are invalid, series are unconfigured, required
        observations are missing, or candidates are conflicting or unrequested.

    Examples
    --------
    >>> from finstack_quant.cashflows.fixings import materialize_fixings
    >>> from finstack_quant.core.market_data import MarketContext
    >>> isinstance(materialize_fixings(MarketContext(), [], []), MarketContext)
    True
    """
    ...
