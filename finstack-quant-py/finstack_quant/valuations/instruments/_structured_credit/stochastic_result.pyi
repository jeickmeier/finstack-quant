"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/structured_credit/stochastic_result.rs``."""

from __future__ import annotations

from finstack_quant.models.capture import PricingCapture

from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable

class StochasticPricingResult(_FactoryOnly):
    """
    Stochastic (scenario-waterfall) pricing result of a structured-credit deal
    (:meth:`StructuredCredit.price_stochastic`'s return value).

    Deal-level present value, loss statistics and Monte Carlo error sit next
    to one ``TranchePricingResult`` per tranche (as dicts). Pools of real
    instruments add the reserve-funding diagnostics
    (:attr:`unfunded_draw_path_fraction`, :attr:`expected_collateral_draws`)
    and the draw spread attribution with its per-path distribution.

    Examples
    --------
    >>> import datetime
    >>> import json
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.dates import DayCount
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.valuations.instruments import (
    ...     AssetPool,
    ...     RepLine,
    ...     StandardDealParams,
    ...     StructuredCredit,
    ...     Tranche,
    ...     TrancheStructure,
    ... )
    >>> as_of, maturity = datetime.date(2024, 1, 15), datetime.date(2031, 1, 15)
    >>> pool = AssetPool("POOL-1", "abs", Currency("USD")).with_rep_lines([
    ...     RepLine(
    ...         id="LINE-1",
    ...         balance=Money(80_000_000.0, Currency("USD")),
    ...         rate=0.07,
    ...         maturity=maturity,
    ...         seasoning_months=12,
    ...         day_count=DayCount.ACT_360,
    ...         asset_type={"type": "first_lien_loan"},
    ...     )
    ... ])
    >>> note = (
    ...     Tranche
    ...     .builder()
    ...     .id("A")
    ...     .attach_pct(0.0)
    ...     .detach_pct(100.0)
    ...     .seniority("senior")
    ...     .balance(Money(80_000_000.0, Currency("USD")))
    ...     .coupon({"fixed": {"rate": "0.05"}})
    ...     .maturity(maturity)
    ...     .build()
    ... )
    >>> deal = StructuredCredit.new_standard(
    ...     "abs",
    ...     StandardDealParams(
    ...         id="ABS-1",
    ...         pool=pool,
    ...         tranches=TrancheStructure([note]),
    ...         closing_date=as_of,
    ...         maturity=maturity,
    ...         discount_curve_id="USD-SOFR-DISC",
    ...     ),
    ... )
    >>> envelope = json.loads(deal.to_json())
    >>> envelope["instrument"]["spec"]["calendar_id"] = "nyse"
    >>> envelope["instrument"]["spec"]["stochastic_seed"] = 42
    >>> deal = StructuredCredit.from_json(json.dumps(envelope))
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-SOFR-DISC", as_of, 0.03, "act_365f"))
    >>> result = deal.price_stochastic(market, as_of, num_paths=4, antithetic=True)
    >>> (result.num_paths, [t["tranche_id"] for t in result.tranche_results])
    (8, ['A'])
    >>> result.unfunded_draw_path_fraction
    0.0
    """

    @staticmethod
    def from_json(json: str) -> StochasticPricingResult:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            JSON-encoded ``StochasticPricingResult`` (the shape ``to_json`` writes).

        Returns
        -------
        StochasticPricingResult
            The decoded result.

        Raises
        ------
        ValueError
            If ``json`` is not valid JSON for the result shape.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import StochasticPricingResult
        >>> try:
        ...     StochasticPricingResult.from_json("{}")
        ... except ValueError:
        ...     print("rejected")
        rejected
        """
        ...
    def to_json(self) -> str:
        """
        Serialize to the JSON shape ``from_json`` accepts.

        Returns
        -------
        str
            JSON-encoded result.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(StochasticPricingResult.from_json, (json,))``.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def to_arrow(self) -> ArrowTable:
        """
        One row per tranche as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``tranche_id``, ``seniority``, ``npv`` (currency units),
        ``price_pct`` (percent of the tranche's current balance),
        ``expected_loss``, ``unexpected_loss``, ``expected_shortfall``
        (currency units), ``attach_pct``, ``detach_pct`` (percent of the
        capital structure), ``wal`` (years, over the paths that returned
        principal, null if no path did), ``paths_with_principal``,
        ``paths_with_principal``, ``principal_path_fraction`` (share of all paths),
        and ``draw_spread_attribution`` (currency units).

        Returns
        -------
        ArrowTable
            The tranche summary.

        Raises
        ------
        ValueError
            If the rows cannot be serialized into an Arrow table.
        """
        ...
    def to_pandas(self) -> pd.DataFrame:
        """
        One row per tranche as a pandas ``DataFrame``.

        Columns: ``tranche_id``, ``seniority``, ``npv`` (currency units),
        ``price_pct`` (percent of the tranche's current balance),
        ``expected_loss``, ``unexpected_loss``, ``expected_shortfall``
        (currency units), ``attach_pct``, ``detach_pct`` (percent of the
        capital structure), ``wal`` (years, over the paths that returned
        principal, null if no path did), ``paths_with_principal``,
        ``paths_with_principal``, ``principal_path_fraction`` (share of all paths),
        and ``draw_spread_attribution`` (currency units).

        Returns
        -------
        pd.DataFrame
            The tranche summary.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the rows cannot be serialized.
        """
        ...
    def to_polars(self) -> pl.DataFrame:
        """
        One row per tranche as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            The tranche summary with the columns documented on :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the rows cannot be serialized.
        """
        ...
    def to_pyarrow(self) -> Any:
        """
        One row per tranche as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            The tranche summary with the columns documented on :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the rows cannot be serialized.
        """
        ...
    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @property
    def capture(self) -> PricingCapture | None:
        """Inspect realized waterfall outcomes and individual draw costs.

        Returns
        -------
        PricingCapture | None
            Requested observations, or None when disabled. The ``draw_spread_attribution``
            column of ``paths.outcomes_table()`` uses the deal currency. Use all
            physical paths for a complete distribution.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def npv(self) -> Money:
        """
        Mean deal present value across paths (pool currency).

        Returns
        -------
        Money
            Currency-tagged present value.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def dirty_price(self) -> float | None:
        """
        Dirty price as a percent of the sum of current tranche balances
        (the same face as the deterministic ``dirty_price`` metric), or
        ``None`` when the current note balance is not positive.

        Returns
        -------
        float | None
            The dirty price when available.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def clean_price(self) -> float | None:
        """
        Clean price as a percent of the sum of current tranche balances, or
        ``None`` when the current note balance is not positive.

        Returns
        -------
        float | None
            The clean price when available.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def discounting_basis(self) -> str:
        """
        Discounting basis used to discount simulated waterfall cashflows.

        Returns
        -------
        str
            Serialized ``DiscountingBasis`` provenance label.

        Raises
        ------
        ValueError
            If the provenance label cannot be serialized.
        """
        ...
    @property
    def projection_measure(self) -> str:
        """
        Probability measure under which collateral scenarios were projected.

        Returns
        -------
        str
            Serialized ``ProjectionMeasure`` provenance label.

        Raises
        ------
        ValueError
            If the provenance label cannot be serialized.
        """
        ...
    @property
    def expected_loss(self) -> Money:
        """
        Expected (mean) loss across paths.

        Returns
        -------
        Money
            Currency-tagged expected loss.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def unexpected_loss(self) -> Money:
        """
        Unexpected loss (standard deviation of the path losses).

        Returns
        -------
        Money
            Currency-tagged unexpected loss.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def expected_shortfall(self) -> Money:
        """
        Expected shortfall of the path losses at :attr:`es_confidence`.

        Returns
        -------
        Money
            Currency-tagged expected shortfall.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def es_confidence(self) -> float:
        """
        Confidence level of :attr:`expected_shortfall` (decimal).

        Returns
        -------
        float
            The confidence level.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def pv_std_error(self) -> float:
        """
        Sample standard error of the mean present value, in currency units.

        Monte Carlo uses the sample standard deviation divided by the square
        root of the independent-estimator count; each antithetic pair
        contributes its average as one observation.

        Returns
        -------
        float
            The standard error.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def pv_confidence_interval(self) -> tuple[float, float]:
        """
        Two-sided 95% Student-t confidence interval of mean present value, in
        currency units. Monte Carlo uses one fewer degree of freedom than the
        independent-estimator count; each antithetic pair counts once.

        Returns
        -------
        tuple[float, float]
            Lower and upper bounds.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def num_paths(self) -> int:
        """
        Number of simulated scenario paths (two per antithetic estimator).

        Monte Carlo sampling uncertainty uses independent estimator counts,
        which equal half this value when antithetic pairing is enabled.

        Returns
        -------
        int
            The path count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def pricing_mode(self) -> dict[str, Any]:
        """
        Pricing mode used, as its serde ``dict``.

        Returns
        -------
        dict[str, Any]
            The ``StructuredCreditPricingMode`` serde shape.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...
    @property
    def unfunded_draw_path_fraction(self) -> float:
        """
        Fraction of paths on which a collateral draw could not be funded from the reserve account and that period's principal collections.

        Returns
        -------
        float
            A fraction in ``[0, 1]``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def expected_collateral_draws(self) -> Money:
        """
        Mean over paths of the collateral draws funded through the reserve account and principal collections.

        Returns
        -------
        Money
            Currency-tagged mean draws.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def draw_spread_attribution(self) -> Money | None:
        """
        Mean draw spread attribution across paths: the value to the deal of its
        revolvers' draws having been made at the contractual margin instead of
        each path's fair spread (negative when spreads widen), or ``None`` when
        not applicable.

        Returns
        -------
        Money | None
            Currency-tagged mean draw spread attribution, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def draw_spread_attribution_std_error(self) -> float | None:
        """
        Standard error of :attr:`draw_spread_attribution` in the NPV currency,
        or ``None`` when draw spread attribution is not applicable.

        Computed from the same independent estimators as ``pv_std_error``
        (antithetic pairs averaged into one observation).

        Returns
        -------
        float | None
            Sampling standard error of the mean draw spread attribution, or ``None``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...
    @property
    def tranche_results(self) -> list[dict[str, Any]]:
        """
        Tranche-level results as a list of dicts (``TranchePricingResult`` serde shape, in capital-structure order).

        Returns
        -------
        list[dict[str, Any]]
            One dict per tranche.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...
