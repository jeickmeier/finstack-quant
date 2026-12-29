"""Stub declarations mirroring ``finstack-quant-py/src/bindings/margin/metrics.rs``."""

from __future__ import annotations

from typing import Any
import pandas as pd
import polars as pl
from finstack_quant.core.currency import Currency
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable

class MarginUtilization:
    """
    Margin utilization result (ratio of posted to required margin).

    Parameters
    ----------
    posted_amount : float
        Margin amount actually posted, in the CSA currency.
    required_amount : float
        Margin amount required by the CSA calculation, in the CSA currency.
    currency : Currency | str
        ISO currency code (both amounts use this currency).

    Returns
    -------
    MarginUtilization
        Utilization metrics.

    Raises
    ------
    ValueError
        If ``currency`` is unrecognized, or either amount is negative,
        non-finite, or outside the representable monetary range.

    Examples
    --------
    >>> u = MarginUtilization(100.0, 100.0, "USD")
    >>> u.is_adequate()
    True
    """

    def __init__(
        self,
        posted_amount: float,
        required_amount: float,
        currency: Currency | str,
    ) -> None:
        """
        Compare posted and required margin in one reporting currency.

        Parameters
        ----------
        posted_amount : float
            Margin already posted, in ``currency`` units.
        required_amount : float
            Margin requirement, in the same ``currency`` units.
        currency : Currency | str
            ISO-4217 code shared by both amounts.

        Raises
        ------
        ValueError
            If ``currency`` is unrecognized, or either amount is negative,
            non-finite, or outside the representable monetary range.
        """
        ...

    @staticmethod
    def from_json(json: str) -> MarginUtilization:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            Canonical JSON for a ``MarginUtilization``.

        Returns
        -------
        MarginUtilization
            Parsed value.

        Raises
        ------
        ValueError
            If the payload is malformed.

        Examples
        --------
        >>> original = MarginUtilization(100.0, 80.0, "USD")
        >>> MarginUtilization.from_json(original.to_json()).to_json() == original.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON accepted by ``from_json``.

        Returns
        -------
        str
            JSON string.

        Raises
        ------
        ValueError
            If serialization fails.

        Examples
        --------
        >>> isinstance(MarginUtilization(100.0, 80.0, "USD").to_json(), str)
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` via the ``to_json`` / ``from_json`` round-trip."""
        ...

    @property
    def posted(self) -> Money:
        """
        Margin amount actually posted, in the CSA currency.

        Returns
        -------
        Money
            Exact posted amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> MarginUtilization(10.0, 20.0, "USD").posted.amount
        10.0
        """
        ...

    @property
    def required(self) -> Money:
        """
        Margin amount required by the CSA calculation, in the CSA currency.

        Returns
        -------
        Money
            Exact required amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> MarginUtilization(10.0, 20.0, "USD").required.amount
        20.0
        """
        ...

    @property
    def ratio(self) -> float:
        """
        Utilization ratio (posted / required).

        Returns
        -------
        float
            Ratio.

            Utilization ratio (posted / required).

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> MarginUtilization(50.0, 100.0, "EUR").ratio
        0.5
        """
        ...

    def is_adequate(self) -> bool:
        """
        Whether margin is adequate (``posted >= required`` in exact decimal arithmetic).

        Returns
        -------
        bool
            Adequacy flag.

        Notes
        -----
        This method does not raise; it returns ``True`` or ``False``.

        Examples
        --------
        >>> MarginUtilization(100.0, 100.0, "USD").is_adequate()
        True
        """
        ...

    def shortfall(self) -> Money:
        """
        Shortfall amount (if any) computed in exact decimal arithmetic.

        Returns
        -------
        Money
            Exact shortfall in the utilization currency.

        Raises
        ------
        ValueError
            If the currencies mismatch or ``required - posted`` overflows the
            representable monetary decimal range.

        Examples
        --------
        >>> import numpy as np
        >>> np.testing.assert_allclose(
        ...     MarginUtilization(0.0, 100.0, "USD").shortfall().amount, 100.0, atol=1e-10, rtol=0
        ... )
        """
        ...

    def __repr__(self) -> str: ...
    def to_arrow(self) -> ArrowTable:
        """
        Export the result as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``posted``, ``required``, ``ratio``, ``shortfall``,
        ``is_adequate``, ``currency``.

        ``posted``, ``required`` and ``shortfall`` are floats in ``currency``.
        ``ratio`` is ``posted / required`` as a decimal fraction (``1.0`` =
        fully covered); it is ``inf`` when nothing is required but margin is
        posted, and ``1.0`` when neither is.

        Returns
        -------
        ArrowTable
            One row describing margin utilization.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the result as a single-row pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row describing margin utilization.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the result as a single-row Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row describing margin utilization.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the result as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row describing margin utilization.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class ExcessCollateral:
    """
    Excess collateral result.

    Parameters
    ----------
    collateral_value : float
        Collateral mark.
    required_value : float
        Required collateral.
    currency : Currency | str
        ISO currency code.

    Returns
    -------
    ExcessCollateral
        Excess or shortfall view.

    Raises
    ------
    ValueError
        If ``currency`` is unrecognized or either amount is negative,
        non-finite, or outside the representable monetary range.

    Examples
    --------
    >>> ExcessCollateral(120.0, 100.0, "USD").has_excess()
    True
    """

    def __init__(
        self,
        collateral_value: float,
        required_value: float,
        currency: Currency | str,
    ) -> None:
        """
        Compare collateral value with the required collateral amount.

        Parameters
        ----------
        collateral_value : float
            Non-negative current collateral mark, in ``currency`` units.
        required_value : float
            Non-negative required collateral amount in the same currency.
        currency : Currency | str
            ISO-4217 code shared by both values.

        Raises
        ------
        ValueError
            If ``currency`` is unrecognized, or either amount is negative,
            non-finite, or outside the representable monetary range.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ExcessCollateral:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            Canonical JSON for a ``ExcessCollateral``.

        Returns
        -------
        ExcessCollateral
            Parsed value.

        Raises
        ------
        ValueError
            If the payload is malformed, contains unknown fields, mixes
            currencies, has negative collateral or required amounts, or has an
            ``excess`` value that does not match
            ``collateral_value - required_value``.

        Examples
        --------
        >>> original = ExcessCollateral(120.0, 100.0, "USD")
        >>> ExcessCollateral.from_json(original.to_json()).to_json() == original.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON accepted by ``from_json``.

        Returns
        -------
        str
            JSON string.

        Raises
        ------
        ValueError
            If serialization fails.

        Examples
        --------
        >>> isinstance(ExcessCollateral(120.0, 100.0, "USD").to_json(), str)
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` via the ``to_json`` / ``from_json`` round-trip."""
        ...

    @property
    def collateral_value(self) -> Money:
        """
        Market value of posted collateral in the CSA currency.

        Returns
        -------
        Money
            Exact collateral mark.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> ExcessCollateral(10.0, 5.0, "USD").collateral_value.amount
        10.0
        """
        ...

    @property
    def required_value(self) -> Money:
        """
        Required collateral amount in the same currency as the mark.

        Returns
        -------
        Money
            Exact requirement.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> ExcessCollateral(10.0, 5.0, "USD").required_value.amount
        5.0
        """
        ...

    @property
    def excess(self) -> Money:
        """
        Excess amount (positive) or shortfall (negative).

        Returns
        -------
        Money
            Exact net excess.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> import numpy as np
        >>> np.testing.assert_allclose(ExcessCollateral(10.0, 5.0, "USD").excess.amount, 5.0, atol=1e-10, rtol=0)
        """
        ...

    def has_excess(self) -> bool:
        """
        Whether there is excess collateral.

        Returns
        -------
        bool
            True if excess > 0.

        Notes
        -----
        This method does not raise; it returns ``True`` or ``False``.

        Examples
        --------
        >>> ExcessCollateral(2.0, 1.0, "USD").has_excess()
        True
        """
        ...

    def has_shortfall(self) -> bool:
        """
        Whether there is a shortfall.

        Returns
        -------
        bool
            True if under-collateralized.

        Notes
        -----
        This method does not raise; it returns ``True`` or ``False``.

        Examples
        --------
        >>> ExcessCollateral(1.0, 2.0, "USD").has_shortfall()
        True
        """
        ...

    def excess_fraction(self) -> float:
        """
        Excess divided by the required value.

        Returns
        -------
        float
            Decimal fraction (0.10 for 10%), or zero for a nonpositive requirement.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.

        Examples
        --------
        >>> isinstance(ExcessCollateral(110.0, 100.0, "USD").excess_fraction(), float)
        True
        """
        ...

    def __repr__(self) -> str: ...
    def to_arrow(self) -> ArrowTable:
        """
        Export the result as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``collateral_value``, ``required_value``, ``excess``,
        ``excess_fraction``, ``has_excess``, ``has_shortfall``,
        ``currency``.

        The three amount columns are floats in ``currency``; ``excess`` is
        ``collateral_value - required_value`` and is negative on a shortfall.
        ``excess_fraction`` is a decimal fraction of ``required_value``
        (``0.1`` = 10% over-collateralised).

        Returns
        -------
        ArrowTable
            One row describing the collateral position.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the result as a single-row pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row describing the collateral position.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the result as a single-row Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row describing the collateral position.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the result as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row describing the collateral position.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class MarginFundingCost:
    """
    Margin funding cost result.

    Parameters
    ----------
    margin_posted : float
        Margin amount actually posted, in the CSA currency.
    funding_rate : float
        Funding rate (annualized).
    collateral_rate : float
        Rate earned on posted collateral, as a decimal.
    currency : Currency | str
        ISO currency code.

    Returns
    -------
    MarginFundingCost
        Annual and periodic funding cost view.

    Raises
    ------
    ValueError
        If ``currency`` is unrecognized, ``margin_posted`` is negative or
        non-finite, either rate or the funding spread is non-finite, or the
        annual cost overflows the representable monetary range.

    Examples
    --------
    >>> m = MarginFundingCost(1e6, 0.05, 0.01, "USD")
    >>> m.spread_rate() == 0.04
    True
    """

    def __init__(
        self,
        margin_posted: float,
        funding_rate: float,
        collateral_rate: float,
        currency: Currency | str,
    ) -> None:
        """
        Describe the annual funding spread and cost of posted margin.

        Parameters
        ----------
        margin_posted : float
            Non-negative posted margin principal, in ``currency`` units.
        funding_rate : float
            Annual funding rate as a decimal, such as ``0.05`` for 5%.
        collateral_rate : float
            Annual collateral remuneration rate as a decimal.
        currency : Currency | str
            ISO-4217 code for the margin and calculated costs.

        Raises
        ------
        ValueError
            If ``currency`` is unrecognized, ``margin_posted`` is negative or
            non-finite, either rate or the funding spread is non-finite, or the
            annual cost is outside the representable monetary range.
        """
        ...

    @staticmethod
    def from_json(json: str) -> MarginFundingCost:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            Canonical JSON for a ``MarginFundingCost``.

        Returns
        -------
        MarginFundingCost
            Parsed value.

        Raises
        ------
        ValueError
            If the payload is malformed, contains unknown fields, mixes
            currencies, has a negative ``margin_posted``, has non-finite rates,
            or has an ``annual_cost`` inconsistent with
            ``margin_posted * (funding_rate - collateral_rate)``.

        Examples
        --------
        >>> original = MarginFundingCost(1e6, 0.05, 0.02, "USD")
        >>> MarginFundingCost.from_json(original.to_json()).to_json() == original.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON accepted by ``from_json``.

        Returns
        -------
        str
            JSON string.

        Raises
        ------
        ValueError
            If serialization fails.

        Examples
        --------
        >>> isinstance(MarginFundingCost(1e6, 0.05, 0.02, "USD").to_json(), str)
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` via the ``to_json`` / ``from_json`` round-trip."""
        ...

    @property
    def margin_posted(self) -> Money:
        """
        Margin amount actually posted, in the CSA currency.

        Returns
        -------
        Money
            Exact margin posted.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> MarginFundingCost(1.0, 0.1, 0.0, "USD").margin_posted.amount
        1.0
        """
        ...

    @property
    def funding_rate(self) -> float:
        """
        Funding rate (annualized).

        Returns
        -------
        float
            Funding rate.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> MarginFundingCost(1.0, 0.06, 0.02, "USD").funding_rate
        0.06
        """
        ...

    @property
    def collateral_rate(self) -> float:
        """
        Rate earned on posted collateral, as a decimal.

        Returns
        -------
        float
            Collateral rate.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> MarginFundingCost(1.0, 0.06, 0.02, "USD").collateral_rate
        0.02
        """
        ...

    @property
    def annual_cost(self) -> Money:
        """
        Annualized funding cost.

        Returns
        -------
        Money
            Exact annual cost amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> import numpy as np
        >>> np.testing.assert_allclose(
        ...     MarginFundingCost(1e6, 0.05, 0.0, "USD").annual_cost.amount, 50_000.0, atol=1e-10, rtol=0
        ... )
        """
        ...

    def spread_rate(self) -> float:
        """
        Funding spread (funding rate − collateral rate).

        Returns
        -------
        float
            Annualized decimal rate (0.02 represents 2%).

        Notes
        -----
        This method does not raise; it returns the stored or derived value.

        Examples
        --------
        >>> import numpy as np
        >>> np.testing.assert_allclose(
        ...     MarginFundingCost(0.0, 0.05, 0.02, "USD").spread_rate(), 0.03, atol=1e-10, rtol=0
        ... )
        """
        ...

    def spread_bp(self) -> float:
        """
        Return the annualized funding spread in basis points.

        Returns
        -------
        float
            Funding rate minus collateral rate, in basis points.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> import numpy as np
        >>> np.testing.assert_allclose(MarginFundingCost(0.0, 0.05, 0.02, "USD").spread_bp(), 300.0, atol=1e-10, rtol=0)
        """
        ...

    def cost_for_period(self, year_fraction: float) -> Money:
        """
        Cost for a specific period.

        Parameters
        ----------
        year_fraction : float
            Non-negative length of period in years.

        Returns
        -------
        Money
            Exact cost over the period.

        Raises
        ------
        ValueError
            If ``year_fraction`` is negative or non-finite, or the period cost
            is outside the representable monetary range.

        Examples
        --------
        >>> import numpy as np
        >>> np.testing.assert_allclose(
        ...     MarginFundingCost(1e6, 0.04, 0.0, "USD").cost_for_period(0.5).amount, 20_000.0, atol=1e-10, rtol=0
        ... )
        """
        ...

    def __repr__(self) -> str: ...
    def to_arrow(self) -> ArrowTable:
        """
        Export the result as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``margin_posted``, ``funding_rate``, ``collateral_rate``,
        ``spread_rate``, ``annual_cost``, ``currency``.

        ``margin_posted`` and ``annual_cost`` are floats in ``currency``; the
        three rate columns are annualized decimal fractions (``0.03`` = 3%).
        ``annual_cost`` is ``margin_posted * spread_rate``, so a collateral rate
        above the funding rate makes it negative (a funding benefit).

        Returns
        -------
        ArrowTable
            One row describing the funding cost.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the result as a single-row pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row describing the funding cost.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the result as a single-row Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row describing the funding cost.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the result as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row describing the funding cost.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class Haircut01:
    """
    Haircut sensitivity: PV change for +1bp haircut change.

    Parameters
    ----------
    collateral_value : float
        Collateral mark.
    current_haircut : float
        Current haircut as decimal.
    currency : Currency | str
        ISO currency code.

    Returns
    -------
    Haircut01
        Sensitivity metrics.

    Raises
    ------
    ValueError
        If ``currency`` is unrecognized, ``collateral_value`` is negative or
        non-finite, ``current_haircut`` is non-finite or outside ``[0, 1]``, or
        the PV change overflows the representable monetary range.

    Examples
    --------
    >>> from finstack_quant.core.money import Money
    >>> h = Haircut01(1e6, 0.05, "USD")
    >>> isinstance(h.pv_change, Money)
    True
    """

    def __init__(
        self,
        collateral_value: float,
        current_haircut: float,
        currency: Currency | str,
    ) -> None:
        """
        Measure collateral-value sensitivity to a one-basis-point haircut increase.

        Parameters
        ----------
        collateral_value : float
            Non-negative pre-haircut collateral mark, in ``currency`` units.
        current_haircut : float
            Current haircut as a decimal fraction in ``[0, 1]``, such as ``0.05`` for 5%.
        currency : Currency | str
            ISO-4217 code for the collateral value and PV change.

        Raises
        ------
        ValueError
            If ``currency`` is unrecognized, ``collateral_value`` is negative
            or non-finite, ``current_haircut`` is non-finite or outside
            ``[0, 1]``, or the PV change is outside the representable monetary
            range.
        """
        ...

    @staticmethod
    def from_json(json: str) -> Haircut01:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            Canonical JSON for a ``Haircut01``.

        Returns
        -------
        Haircut01
            Parsed value.

        Raises
        ------
        ValueError
            If the payload is malformed, contains unknown fields, mixes
            currencies, has a negative ``collateral_value``, has
            ``current_haircut`` outside ``[0, 1]``, or has a ``pv_change``
            inconsistent with ``collateral_value * 0.0001``.

        Examples
        --------
        >>> original = Haircut01(1e6, 0.05, "USD")
        >>> Haircut01.from_json(original.to_json()).to_json() == original.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON accepted by ``from_json``.

        Returns
        -------
        str
            JSON string.

        Raises
        ------
        ValueError
            If serialization fails.

        Examples
        --------
        >>> isinstance(Haircut01(1e6, 0.05, "USD").to_json(), str)
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` via the ``to_json`` / ``from_json`` round-trip."""
        ...

    @property
    def collateral_value(self) -> Money:
        """
        Market value of posted collateral in the CSA currency.

        Returns
        -------
        Money
            Exact collateral mark.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> Haircut01(100.0, 0.1, "USD").collateral_value.amount
        100.0
        """
        ...

    @property
    def current_haircut(self) -> float:
        """
        Current haircut (decimal).

        Returns
        -------
        float
            Haircut.

            Current haircut (decimal).

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> Haircut01(100.0, 0.1, "USD").current_haircut
        0.1
        """
        ...

    @property
    def pv_change(self) -> Money:
        """
        PV change for +1bp haircut.

        Returns
        -------
        Money
            Exact sensitivity amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.core.money import Money
        >>> isinstance(Haircut01(1e6, 0.05, "USD").pv_change, Money)
        True
        """
        ...

    def haircut_bp(self) -> float:
        """
        Current haircut in basis points.

        Returns
        -------
        float
            Haircut in bp.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.

        Examples
        --------
        >>> Haircut01(1.0, 0.01, "USD").haircut_bp()
        100.0
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the result as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``collateral_value``, ``current_haircut``, ``haircut_bp``,
        ``pv_change``, ``currency``. ``collateral_value`` and ``pv_change``
        are floats in ``currency``; ``current_haircut`` is a decimal fraction
        and ``haircut_bp`` the same haircut in basis points.

        Returns
        -------
        ArrowTable
            One row describing the haircut sensitivity.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.

        Examples
        --------
        >>> float(Haircut01(1.0, 0.01, "USD").to_arrow().to_dict()["haircut_bp"][0])
        100.0
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the result as a single-row pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row describing the haircut sensitivity.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.

        Examples
        --------
        >>> float(Haircut01(1.0, 0.01, "USD").to_pandas()["haircut_bp"].iloc[0])
        100.0
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the result as a single-row Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row describing the haircut sensitivity.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the result as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row describing the haircut sensitivity.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str: ...
