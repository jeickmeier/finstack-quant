"""Snapshots of repricing runs, simulation estimates and contract strips.

Examples:
--------
>>> from finstack_quant import reporting
>>> from finstack_quant.valuations.instruments import Bond, price_instrument
>>> from finstack_quant.core.market_data import MarketContext, DiscountCurve
>>> bond = Bond.example()
>>> day = bond.issue_date
>>> def price(rate):
...     curve = DiscountCurve.flat(bond.discount_curve_id, day, rate, "act_365f")
...     return price_instrument(bond, MarketContext().insert(curve), day)
>>> profile = reporting.PriceProfile.sweep([0.03, 0.04], price)
>>> list(profile.results)
[0.03, 0.04]
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import InitVar, dataclass, field
from math import isfinite
from types import MappingProxyType
from typing import TYPE_CHECKING, Self

from .accessors import (
    CdsOptionSmilePlots,
    CdsSpreadCurvePlots,
    EstimateProfilePlots,
    ExecutionCostPlots,
    FuturesCurvePlots,
    FxForwardCurvePlots,
    HorizonSweepPlots,
    McConvergencePlots,
    MetricGridPlots,
    PikTogglePlots,
    PrepaymentSensitivityPlots,
    PriceProfilePlots,
    PriceSpreadPlots,
    PriceYieldPlots,
    TrancheLossesPlots,
)

if TYPE_CHECKING:
    from collections.abc import Callable, Iterable, Sequence
    from datetime import date

    import pandas as pd
    import polars as pl
    import pyarrow as pa

    from finstack_quant.core.market_data import DateLike, MarketContext
    from finstack_quant.core.table import ArrowTable
    from finstack_quant.models.liquidity import ImpactEstimate
    from finstack_quant.models.monte_carlo import Estimate, MoneyEstimate
    from finstack_quant.scenarios import HorizonResult
    from finstack_quant.valuations import ValuationResult
    from finstack_quant.valuations.instruments import (
        BondQuoteSet,
        CdsIndex,
        CdsOption,
        CdsTranche,
        CreditDefaultSwap,
        FxForward,
        MertonMcResult,
    )


class _Report:
    """Export one row per supplied point in input order."""

    def _rows(self) -> list[dict[str, object]]:
        raise NotImplementedError

    def _columns(self) -> dict[str, list[object]]:
        rows = self._rows()
        if not rows:
            raise ValueError("Supply at least one observation.")
        # Later valuations may carry metrics absent from the first one.
        names = dict.fromkeys(name for row in rows for name in row)
        return {name: [row.get(name) for row in rows] for name in names}

    def to_pyarrow(self) -> pa.Table:
        """Build a PyArrow table in input order, retaining native metric units.

        Returns:
            Table: One record per valuation, estimate or quote.

        Raises:
            ModuleNotFoundError: If PyArrow is unavailable.
            ValueError: If no observations were supplied.
        """
        import pyarrow as pa

        return pa.table(self._columns())

    def to_arrow(self) -> ArrowTable:
        """Export unscaled observations as an engine Arrow table.

        Returns:
            ArrowTable: One record per supplied point in input order.

        Raises:
            ModuleNotFoundError: If PyArrow is unavailable.
            ValueError: If empty or the engine cannot decode a column.
        """
        import pyarrow as pa

        from finstack_quant.core.table import ArrowTable

        table = self.to_pyarrow()
        stream = pa.BufferOutputStream()
        with pa.ipc.new_stream(stream, table.schema) as writer:
            writer.write_table(table)
        return ArrowTable.from_ipc(stream.getvalue().to_pybytes())

    def to_pandas(self) -> pd.DataFrame:
        """Export the observations in input order with unscaled values.

        Returns:
            DataFrame: A pandas frame with one row per point.

        Raises:
            ModuleNotFoundError: If pandas is unavailable.
            ValueError: If no observations were supplied.
        """
        import pandas as pd

        return pd.DataFrame(self._columns())

    def to_polars(self) -> pl.DataFrame:
        """Export the observations in input order with unscaled values.

        Returns:
            DataFrame: A Polars frame with one row per point.

        Raises:
            ModuleNotFoundError: If Polars is unavailable.
            ValueError: If no observations were supplied.
        """
        import polars as pl

        return pl.DataFrame(self._columns())


def _mark(mark: ValuationResult) -> dict[str, object]:
    return {
        "instrument_id": mark.instrument_id,
        "as_of": mark.as_of,
        "currency": mark.currency,
        "pv": mark.value.amount,
        **{f"metric::{k}": v for k, v in mark.metrics.items()},
    }


def _estimate(value: Estimate | MoneyEstimate) -> dict[str, object]:
    from finstack_quant.models.monte_carlo import MoneyEstimate

    if isinstance(value, MoneyEstimate):
        return {
            "paths": value.num_simulated_paths,
            "mean": value.mean.amount,
            "currency": str(value.mean.currency),
            "ci_lower": value.ci_lower.amount if value.ci_lower is not None else None,
            "ci_upper": value.ci_upper.amount if value.ci_upper is not None else None,
        }
    return {
        "paths": value.num_simulated_paths,
        "mean": value.mean,
        "ci_lower": value.ci_lower,
        "ci_upper": value.ci_upper,
    }


def _levels[K: (float, tuple[float, float])](levels: Iterable[K], *, grid: bool = False) -> tuple[K, ...]:
    keys = tuple(levels)
    for key in keys:
        if grid != isinstance(key, tuple) or (isinstance(key, tuple) and len(key) != 2):
            raise ValueError("Supply (x, y) pairs for a grid and single levels for a profile.")
        if any(isinstance(x, bool) or not isfinite(x) for x in (key if isinstance(key, tuple) else (key,))):
            raise ValueError("Supply finite scenario levels.")
    if not keys or len(set(keys)) != len(keys):
        raise ValueError("Supply distinct scenario levels.")
    return keys


@dataclass(frozen=True)
class _Sweep[K: (float, tuple[float, float]), V](_Report):
    """A fixed set of distinct input coordinates and their computed results."""

    results: Mapping[K, V]

    def __post_init__(self) -> None:
        object.__setattr__(self, "results", MappingProxyType(dict(self.results)))

    @classmethod
    def sweep(cls, levels: Iterable[K], reprice: Callable[[K], V]) -> Self:
        """Evaluate each distinct coordinate once, in input order.

        Args:
            levels: Nonempty finite scenario levels in the input's native units. For a grid pass (x, y) pairs.
            reprice: Return the corresponding native result for one level or pair. Exceptions propagate.

        Returns:
            Self: Snapshot of the computed results keyed by the input coordinates.

        Raises:
            ValueError: If levels are empty, nonfinite or repeated.

        Examples:
            >>> from finstack_quant import reporting
            >>> from finstack_quant.valuations.instruments import Bond, price_instrument
            >>> from finstack_quant.core.market_data import MarketContext, DiscountCurve
            >>> bond = Bond.example()
            >>> def price(rate):
            ...     curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, rate, "act_365f")
            ...     return price_instrument(bond, MarketContext().insert(curve), bond.issue_date)
            >>> list(reporting.PriceProfile.sweep([0.03, 0.04], price).results)
            [0.03, 0.04]
        """
        keys = _levels(levels, grid=issubclass(cls, MetricGrid))
        return cls({key: reprice(key) for key in keys})


@dataclass(frozen=True)
class _Quotes(_Report):
    quotes: Sequence[BondQuoteSet] | Mapping[float, ValuationResult]

    def __post_init__(self) -> None:
        snapshot = MappingProxyType(dict(self.quotes)) if isinstance(self.quotes, Mapping) else tuple(self.quotes)
        object.__setattr__(self, "quotes", snapshot)

    @classmethod
    def sweep(cls, levels: Iterable[float], reprice: Callable[[float], ValuationResult]) -> Self:
        """Reprice one instrument at each clean price in points per hundred.

        Args:
            levels: Distinct finite clean price quotes in input order.
            reprice: Produce a valuation with the requested yield or spread metric for each price.

        Returns:
            Self: Quotes keyed by clean price.

        Raises:
            ValueError: If prices are empty, nonfinite or repeated.
        """
        return cls({price: reprice(price) for price in _levels(levels)})

    def _rows(self) -> list[dict[str, object]]:
        if isinstance(self.quotes, Mapping):
            return [{"clean_price_pct": price, **_mark(v)} for price, v in self.quotes.items()]
        return [{name: values[0] for name, values in q.to_arrow().to_dict().items()} for q in self.quotes]


@dataclass(frozen=True)
class PriceProfile(_Sweep[float, "ValuationResult"]):
    """Plot an instrument's repriced PV or metric against one scenario coordinate.

    Parameters
    ----------
    results : Mapping[float, ValuationResult]
        Finite levels mapped to native valuations of the same instrument, on
        one date in one currency. Supply full pricing results, including any
        position quantity. Levels are displayed in increasing order.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument
    >>> bond = Bond.example()
    >>> def mark(rate):
    ...     curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, rate, "act_365f")
    ...     return price_instrument(bond, MarketContext().insert(curve), bond.issue_date)
    >>> grid = {rate: mark(rate) for rate in [0.03, 0.04, 0.05]}
    >>> ax = reporting.PriceProfile(grid).plot(xlabel="Continuous rate (decimal)", ax=Figure().subplots())
    >>> ax.get_ylabel()
    'PV (USD)'
    """

    results: Mapping[float, ValuationResult]

    def _rows(self) -> list[dict[str, object]]:
        return [{"level": x, **_mark(v)} for x, v in self.results.items()]

    @property
    def plot(self) -> PriceProfilePlots:
        """Access the PriceProfilePlots helper for this snapshot.

        Does not raise.

        Returns:
            PriceProfilePlots: Bound chart using the stored observations.
        """
        return PriceProfilePlots(self)


@dataclass(frozen=True)
class MetricGrid(_Sweep[tuple[float, float], "ValuationResult"]):
    """Show a two-factor repricing matrix of PV or a single reported metric.

    Parameters
    ----------
    results : mapping of (float, float) to ValuationResult
        Finite (horizontal, vertical) scenario coordinates mapped to native
        valuations for one trade, date and currency. Missing combinations stay
        blank. Each distinct coordinate occupies one column or row.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant.valuations.instruments import Bond, price_instrument
    >>> from finstack_quant import reporting
    >>> bond = Bond.example()
    >>> day = bond.issue_date
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> mark = price_instrument(bond, market, day, metrics=["dv01"])
    >>> ax = reporting.MetricGrid({(0, 0): mark}).plot(
    ...     "dv01", xlabel="Rate (bp)", ylabel="Spread (bp)", ax=Figure().subplots()
    ... )
    >>> float(ax.images[0].get_array()[0, 0]) == mark["dv01"]
    True
    """

    results: Mapping[tuple[float, float], ValuationResult]

    def _rows(self) -> list[dict[str, object]]:
        return [{"x": xy[0], "y": xy[1], **_mark(v)} for xy, v in self.results.items()]

    @property
    def plot(self) -> MetricGridPlots:
        """Access the MetricGridPlots helper for this snapshot.

        Does not raise.

        Returns:
            MetricGridPlots: Bound chart using the stored observations.
        """
        return MetricGridPlots(self)


@dataclass(frozen=True)
class PriceYield(_Quotes):
    """Trace clean price against the quoted yield for a bond or loan.

    Parameters
    ----------
    quotes : sequence of BondQuoteSet or mapping of float to ValuationResult
        Outputs of compute_quotes for one bond on one date, or clean quote
        levels mapped to price_instrument results for the same instrument,
        date and currency. For the mapping, use the quoted_clean_price_pct
        passed to each valuation (98.5 means 98.5% of outstanding par).
        BondQuoteSet carries no instrument or date, so group it before plotting.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import Bond, compute_quotes
    >>> bond = Bond.example()
    >>> day = bond.issue_date
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> grid = [compute_quotes(bond, market, day, {"ytm": y}) for y in (0.03, 0.05)]
    >>> ax = reporting.PriceYield(grid).plot(ax=Figure().subplots())
    >>> ax.get_xlabel()
    'Yield to maturity'
    """

    @property
    def plot(self) -> PriceYieldPlots:
        """Access the PriceYieldPlots helper for this snapshot.

        Does not raise.

        Returns:
            PriceYieldPlots: Bound chart using the stored observations.
        """
        return PriceYieldPlots(self)


@dataclass(frozen=True)
class PriceSpread(_Quotes):
    """Trace a bond's or loan's clean price against spread in basis points.

    Parameters
    ----------
    quotes : sequence of BondQuoteSet or mapping of float to ValuationResult
        Bond quotes from compute_quotes or clean quote levels mapped to
        price_instrument results. Supply one instrument, date and currency.
        Mapping keys must be the quoted_clean_price_pct used for each mark
        (100 means par). BondQuoteSet carries no instrument or date.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import Bond, compute_quotes
    >>> bond = Bond.example()
    >>> day = bond.issue_date
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> grid = [compute_quotes(bond, market, day, {"clean_price_pct": p}) for p in (97.0, 103.0)]
    >>> ax = reporting.PriceSpread(grid).plot(ax=Figure().subplots())
    >>> ax.get_xlabel()
    'Z-spread (bp)'
    """

    @property
    def plot(self) -> PriceSpreadPlots:
        """Access the PriceSpreadPlots helper for this snapshot.

        Does not raise.

        Returns:
            PriceSpreadPlots: Bound chart using the stored observations.
        """
        return PriceSpreadPlots(self)


@dataclass(frozen=True)
class HorizonSweep(_Sweep[float, "HorizonResult"]):
    """Trace the holding-period total return across a sweep of one scenario shock to read the breakeven.

    Parameters
    ----------
    results : mapping of float to HorizonResult
        Shock size mapped to the ``scenarios.compute_horizon_return`` result
        under that shock, for example spread widening in basis points over a
        three-month hold. Each point plots the engine's ``total_return``, a
        decimal return on the opening value without annualization. Keys are
        drawn in ascending order.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import MarketContext, DiscountCurve
    >>> from finstack_quant import reporting
    >>> from finstack_quant.scenarios import OperationSpec, ScenarioSpec, compute_horizon_return
    >>> from finstack_quant.valuations.instruments import Bond
    >>> bond = Bond.example()
    >>> day = "2025-01-15"
    >>> market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, day, 0.04, "act_365f"))
    >>> def shocked(bp):
    ...     op = OperationSpec.curve_parallel_bp("discount", bond.discount_curve_id, bp)
    ...     return compute_horizon_return(
    ...         bond,
    ...         market,
    ...         day,
    ...         ScenarioSpec(f"up-{bp}", [op]),
    ...         {
    ...             "method": "parallel",
    ...             "execution_policy": "parallel",
    ...             "full_cross_attribution": False,
    ...             "residual_abs": 1,
    ...             "residual_fraction": 0.001,
    ...         },
    ...     )
    >>> ax = reporting.HorizonSweep({bp: shocked(bp) for bp in (0, 25, 50)}).plot(
    ...     xlabel="Rates (bp)", ax=Figure().subplots()
    ... )
    >>> ax.lines[0].get_xdata().tolist()
    [0, 25, 50]
    """

    results: Mapping[float, HorizonResult]

    def _rows(self) -> list[dict[str, object]]:
        return [
            {"level": x, "horizon_days": v.horizon_days, "total_return": v.total_return}
            for x, v in self.results.items()
        ]

    @property
    def plot(self) -> HorizonSweepPlots:
        """Access the HorizonSweepPlots helper for this snapshot.

        Does not raise.

        Returns:
            HorizonSweepPlots: Bound chart using the stored observations.
        """
        return HorizonSweepPlots(self)


@dataclass(frozen=True)
class PikToggle(_Sweep[float, "MertonMcResult"]):
    """Compare how often a toggle bond pays in kind with how often its issuer defaults across a sweep.

    Parameters
    ----------
    results : mapping of float to MertonMcResult
        Swept input mapped to the ``Bond.price_merton_mc`` result priced with
        it, for example firm asset value to the run with that asset value.
        Each point plots the engine's ``average_pik_fraction`` (share of
        coupon decisions paid in kind) and ``path_statistics.default_rate``
        as given. Keys are drawn in ascending order.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel, ToggleExerciseModel
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import Bond, MertonMcConfig, PikMode, PikSchedule
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .id("T")
    ...     .notional(Money(100, "USD"))
    ...     .issue_date("2025-01-15")
    ...     .maturity("2027-01-15")
    ...     .discount_curve_id("USD-OIS")
    ...     .instrument_pricing_overrides({
    ...         "model_config": {"mc_paths": 64, "mc_antithetic": True, "mc_seed_scenario": "base"}
    ...     })
    ...     .build()
    ... )
    >>> runs = {
    ...     assets: bond.price_merton_mc(
    ...         MertonMcConfig(
    ...             MertonModel(
    ...                 assets, 0.25, 80.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
    ...             ),
    ...             0.4,
    ...             4,
    ...         )
    ...         .pik_schedule(PikSchedule.uniform(PikMode.toggle(0.08, 0.10)))
    ...         .toggle_model(ToggleExerciseModel.threshold("leverage", 0.8, "above")),
    ...         0.04,
    ...         "2025-01-15",
    ...     )
    ...     for assets in (90.0, 180.0)
    ... }
    >>> ax = reporting.PikToggle(runs).plot(currency="USD", ax=Figure().subplots())
    >>> [line.get_label() for line in ax.lines]
    ['Coupons paid in kind', 'Paths that default']
    """

    results: Mapping[float, MertonMcResult]

    def _rows(self) -> list[dict[str, object]]:
        return [
            {"level": x, "average_pik_fraction": v.average_pik_fraction, "default_rate": v.path_statistics.default_rate}
            for x, v in self.results.items()
        ]

    @property
    def plot(self) -> PikTogglePlots:
        """Access the PikTogglePlots helper for this snapshot.

        Does not raise.

        Returns:
            PikTogglePlots: Bound chart using the stored observations.
        """
        return PikTogglePlots(self)


@dataclass(frozen=True)
class PrepaymentSensitivity(_Sweep[float, "ValuationResult"]):
    """Compare separately priced mortgage scenarios across annual prepayment assumptions.

    Parameters
    ----------
    results : mapping of float to ValuationResult
        Annual constant CPR as a decimal in [0, 1] mapped to the result priced
        at that speed. Use one instrument ID, currency and valuation date.
        The caller supplies the CPR coordinates and holds the other inputs fixed.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.cashflows.builder import PrepaymentModelSpec
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import AgencyMbsPassthrough, price_instrument
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2024-01-01", 0.04, "act_365f"))
    >>> results = {}
    >>> for cpr in [0.05, 0.10]:
    ...     pool = (
    ...         AgencyMbsPassthrough
    ...         .example()
    ...         .to_builder()
    ...         .prepayment_spec(PrepaymentModelSpec.constant_cpr(cpr))
    ...         .build()
    ...     )
    ...     results[cpr] = price_instrument(pool, market, "2024-01-01", metrics=["wal"])
    >>> ax = reporting.PrepaymentSensitivity(results).plot(ax=Figure().subplots())
    >>> list(ax.lines[0].get_ydata()) == [result["wal"] for result in results.values()]
    True
    """

    results: Mapping[float, ValuationResult]

    def _rows(self) -> list[dict[str, object]]:
        return [{"cpr": x, **_mark(v)} for x, v in self.results.items()]

    @property
    def plot(self) -> PrepaymentSensitivityPlots:
        """Access the PrepaymentSensitivityPlots helper for this snapshot.

        Does not raise.

        Returns:
            PrepaymentSensitivityPlots: Bound chart using the stored observations.
        """
        return PrepaymentSensitivityPlots(self)


@dataclass(frozen=True)
class McConvergence(_Report):
    """Compare native Monte Carlo price estimates across simulation budgets.

    Parameters
    ----------
    estimates : Sequence[MoneyEstimate]
        Estimates for one contract in one currency. Counts include both
        antithetic legs and all Sobol points. Use the same pricing setup when
        comparing runs. Repeated path counts, such as runs that differ only
        in their seed, share one horizontal position.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer
    >>> from finstack_quant import reporting
    >>> call = dict(
    ...     spot=100, strike=100, rate=0.05, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
    ... )
    >>> grid = {"type": "times", "times": [0.0, 1.0]}
    >>> marks = [EuropeanPricer(n, 7, False, False).price_gbm(call, grid, currency="USD").estimate for n in [128, 512]]
    >>> ax = reporting.McConvergence(marks).plot(ax=Figure().subplots())
    >>> list(ax.lines[0].get_xdata()) == [128, 512]
    True
    """

    estimates: Sequence[MoneyEstimate]

    def __post_init__(self) -> None:
        object.__setattr__(self, "estimates", tuple(self.estimates))

    @classmethod
    def sweep(cls, levels: Iterable[int], reprice: Callable[[int], MoneyEstimate]) -> Self:
        """Run a simulation at each requested path budget.

        Args:
            levels: Positive path budgets, including repeated runs in the desired order.
            reprice: Return the native money estimate for each requested budget.

        Returns:
            Self: Ordered estimates carrying actual simulated path counts.

        Raises:
            ValueError: If budgets are missing or nonpositive.

        Examples:
        --------
        >>> from matplotlib.figure import Figure
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> from finstack_quant import reporting
        >>> call = dict(
        ...     spot=100, strike=100, rate=0.05, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
        ... )
        >>> grid = {"type": "times", "times": [0.0, 1.0]}
        >>> curve = reporting.McConvergence.sweep(
        ...     [128, 512], lambda n: EuropeanPricer(n, 7, False, False).price_gbm(call, grid, currency="USD").estimate
        ... )
        >>> ax = curve.plot(ax=Figure().subplots())
        >>> list(ax.lines[0].get_xdata()) == [128, 512]
        True
        """
        budgets = tuple(levels)
        if not budgets or any(isinstance(x, bool) or not isinstance(x, int) or x <= 0 for x in budgets):
            raise ValueError("Supply positive simulation budgets.")
        return cls(tuple(reprice(x) for x in budgets))

    def _rows(self) -> list[dict[str, object]]:
        return [_estimate(v) for v in self.estimates]

    @property
    def plot(self) -> McConvergencePlots:
        """Access the McConvergencePlots helper for this snapshot.

        Does not raise.

        Returns:
            McConvergencePlots: Bound chart using the stored observations.
        """
        return McConvergencePlots(self)


@dataclass(frozen=True)
class EstimateProfile(_Sweep[float, "MoneyEstimate | Estimate"]):
    """Draw Monte Carlo estimates with their 95% confidence intervals against one input level.

    Parameters
    ----------
    results : mapping of float to MoneyEstimate or Estimate
        Finite input levels, such as spot levels or path counts, mapped to
        engine estimates: a pricer's ``estimate`` (MoneyEstimate) or a Greek
        such as LrmGreeks.delta (Estimate). Drawn in increasing level order.
        Money estimates must share one currency.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer
    >>> from finstack_quant import reporting
    >>> grid = {"type": "times", "times": [0.0, 1.0]}
    >>> def call(spot):
    ...     return dict(
    ...         spot=spot, strike=100, rate=0.05, dividend_yield=0, volatility=0.2, time_to_expiry=1, option_type="call"
    ...     )
    >>> marks = {
    ...     s: EuropeanPricer(512, 7, False, False).price_gbm(call(s), grid, currency="USD").estimate
    ...     for s in (90.0, 110.0)
    ... }
    >>> ax = reporting.EstimateProfile(marks).plot(xlabel="Spot", label="Call", ax=Figure().subplots())
    >>> ax.get_ylabel()
    'Price (USD)'
    """

    results: Mapping[float, MoneyEstimate | Estimate]

    def _rows(self) -> list[dict[str, object]]:
        return [{"level": x, **_estimate(v)} for x, v in self.results.items()]

    @property
    def plot(self) -> EstimateProfilePlots:
        """Access the EstimateProfilePlots helper for this snapshot.

        Does not raise.

        Returns:
            EstimateProfilePlots: Bound chart using the stored observations.
        """
        return EstimateProfilePlots(self)


@dataclass(frozen=True)
class ExecutionCost(_Sweep[float, "ImpactEstimate"]):
    """Trade off expected market-impact cost against timing risk across liquidation horizons.

    Parameters
    ----------
    results : mapping of float to ImpactEstimate
        Liquidation horizon in trading days mapped to the model's estimate for
        that horizon, for example AlmgrenChrissModel.estimate_cost of the same
        order at each horizon. Each line plots the engine's amounts as given.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.models.liquidity import AlmgrenChrissModel, TradeParams
    >>> from finstack_quant import reporting
    >>> model = AlmgrenChrissModel(1e-7, 1e-4, 0.5)
    >>> plans = {days: model.estimate_cost(TradeParams(10_000.0, days, 0.02, 100.0)) for days in (1, 5)}
    >>> ax = reporting.ExecutionCost(plans).plot(currency="USD", ax=Figure().subplots())
    >>> [line.get_label() for line in ax.lines], ax.get_ylabel()
    (['Expected cost', 'Permanent impact', 'Execution risk (1 sd)'], 'Cost (USD)')
    """

    results: Mapping[float, ImpactEstimate]

    def _rows(self) -> list[dict[str, object]]:
        return [
            {
                "days": x,
                "total_cost": v.total_cost,
                "permanent_impact": v.permanent_impact,
                "execution_risk": v.execution_risk,
            }
            for x, v in self.results.items()
        ]

    @property
    def plot(self) -> ExecutionCostPlots:
        """Access the ExecutionCostPlots helper for this snapshot.

        Does not raise.

        Returns:
            ExecutionCostPlots: Bound chart using the stored observations.
        """
        return ExecutionCostPlots(self)


@dataclass(frozen=True)
class CdsSpreadCurve(_Report):
    """Plot the term structure of single-name or index CDS par spreads.

    Parameters
    ----------
    pairs : sequence of (CreditDefaultSwap or CdsIndex, ValuationResult)
        Contracts for one credit curve paired with valuations by instrument ID.
        Use one contract per premium-leg end date. Request par_spread in basis points.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import CreditDefaultSwap, price_instrument
    >>> today = date(2025, 1, 15)
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", today, 0.04, "act_365f"))
    >>> _ = market.insert(HazardCurve.flat("CORP-HAZARD", today, 0.02, 0.4, "act_365f"))
    >>> cds = CreditDefaultSwap.example()
    >>> result = price_instrument(cds, market, today, metrics=["par_spread"])
    >>> ax = reporting.CdsSpreadCurve([(cds, result)]).plot(ax=Figure().subplots())
    >>> float(ax.lines[0].get_ydata()[0]) == result["par_spread"]
    True
    """

    pairs: Sequence[tuple[CreditDefaultSwap | CdsIndex, ValuationResult]]

    def __post_init__(self) -> None:
        object.__setattr__(self, "pairs", tuple(self.pairs))
        from .plots._credit_derivatives import _check_pairs

        _check_pairs(self.pairs)

    def _rows(self) -> list[dict[str, object]]:
        return [
            {"maturity": t.premium_leg.end, "credit_curve_id": t.protection_leg.credit_curve_id, **_mark(v)}
            for t, v in self.pairs
        ]

    @property
    def plot(self) -> CdsSpreadCurvePlots:
        """Access the CdsSpreadCurvePlots helper for this snapshot.

        Does not raise.

        Returns:
            CdsSpreadCurvePlots: Bound chart using the stored observations.
        """
        return CdsSpreadCurvePlots(self)


@dataclass(frozen=True)
class CdsOptionSmile(_Report):
    """Plot CDS option implied volatility against spread or clean-price strike.

    Parameters
    ----------
    pairs : sequence of (CdsOption, float)
        One option expiry, underlying credit curve, currency and maturity.
        Pair each option with the annual decimal lognormal volatility returned
        by its implied_vol method. Supply one strike convention throughout.
    as_of : date
        Common valuation date used to invert the premiums, before expiry.

    Raises:
    ------
    ValueError
        If quotes are empty, currencies differ, volatility is negative or
        nonfinite, or the observation date reaches exercise.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import CdsOption
    >>> today = date(2025, 1, 15)
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", today, 0.04, "act_365f"))
    >>> _ = market.insert(HazardCurve.flat("CORP-HAZARD", today, 0.02, 0.4, "act_365f"))
    >>> trade = CdsOption.example()
    >>> vol = trade.implied_vol(market, today, Money(175_000, "USD"), Money(0.01, "USD"))
    >>> ax = reporting.CdsOptionSmile([(trade, vol)], today).plot(ax=Figure().subplots())
    >>> float(ax.lines[0].get_ydata()[0]) == vol
    True
    """

    pairs: Sequence[tuple[CdsOption, float]]
    as_of: date

    def __post_init__(self) -> None:
        object.__setattr__(self, "pairs", tuple(self.pairs))
        if not self.pairs:
            raise ValueError("Supply at least one option and implied volatility.")
        if any(not isfinite(vol) or vol < 0 for _, vol in self.pairs):
            raise ValueError("Implied volatility must be finite and nonnegative.")
        if any(self.as_of >= t.expiry for t, _ in self.pairs):
            raise ValueError("Select a valuation date before option expiry.")
        if len({str(t.notional.currency) for t, _ in self.pairs}) > 1:
            raise ValueError("Select options in one currency.")

    def _rows(self) -> list[dict[str, object]]:
        return [
            {
                "expiry": t.expiry,
                "underlying_maturity": t.underlying_maturity,
                "credit_curve_id": t.credit_curve_id,
                "strike_kind": next(iter(t.strike)),
                "strike": float(next(iter(t.strike.values()))),
                "instrument_id": t.id,
                "as_of": self.as_of,
                "currency": str(t.notional.currency),
                "implied_vol": v,
            }
            for t, v in self.pairs
        ]

    @property
    def plot(self) -> CdsOptionSmilePlots:
        """Access the CdsOptionSmilePlots helper for this snapshot.

        Does not raise.

        Returns:
            CdsOptionSmilePlots: Bound chart using the stored observations.
        """
        return CdsOptionSmilePlots(self)


@dataclass(frozen=True)
class TrancheLosses(_Report):
    """Compare expected loss through maturity across CDS index tranches.

    Parameters
    ----------
    pairs : sequence of (CdsTranche, ValuationResult)
        One index series, version and maturity, paired by instrument ID.
        Request expected_loss for each trade. The native amount excludes prior
        losses and reflects each trade's notional. Use equal notionals to compare
        the effect of subordination alone.

    Examples:
    --------
    >>> from datetime import date
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import BaseCorrelationCurve, CreditIndexData
    >>> from finstack_quant.core.market_data import DiscountCurve, HazardCurve, MarketContext
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import CdsTranche, price_instrument
    >>> trade = CdsTranche.example()
    >>> today = date(2025, 1, 15)
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", today, 0.04, "act_365f"))
    >>> hazard = HazardCurve.flat(trade.credit_index_id, today, 0.02, 0.4, "act_365f")
    >>> corr = BaseCorrelationCurve("BC", [(3.0, 0.20), (7.0, 0.25), (100.0, 0.50)])
    >>> from finstack_quant.models.correlation import CopulaSpec
    >>> binding = {
    ...     "series": 42,
    ...     "index_version": 1,
    ...     "maturity": "2029-12-20",
    ...     "market_origin": "2025-01-15",
    ...     "curve_id": "BC",
    ...     "quote_ids": [],
    ...     "copula_fingerprint": CopulaSpec.gaussian().fingerprint(),
    ... }
    >>> data = CreditIndexData(125, 0.4, hazard, corr, [binding])
    >>> _ = market.insert(hazard).insert(corr).insert_credit_index(trade.credit_index_id, data)
    >>> result = price_instrument(trade, market, today, metrics=["expected_loss"])
    >>> ax = reporting.TrancheLosses([(trade, result)]).plot(ax=Figure().subplots())
    >>> float(ax.patches[0].get_height()) == result["expected_loss"]
    True
    """

    pairs: Sequence[tuple[CdsTranche, ValuationResult]]

    def __post_init__(self) -> None:
        object.__setattr__(self, "pairs", tuple(self.pairs))
        from .plots._credit_derivatives import _check_pairs

        _check_pairs(self.pairs)

    def _rows(self) -> list[dict[str, object]]:
        return [
            {
                "index_name": t.index_name,
                "series": t.series,
                "index_version": t.index_version,
                "maturity": t.maturity,
                "attach_pct": t.attach_pct,
                "detach_pct": t.detach_pct,
                **_mark(v),
            }
            for t, v in self.pairs
        ]

    @property
    def plot(self) -> TrancheLossesPlots:
        """Access the TrancheLossesPlots helper for this snapshot.

        Does not raise.

        Returns:
            TrancheLossesPlots: Bound chart using the stored observations.
        """
        return TrancheLossesPlots(self)


@dataclass(frozen=True)
class FuturesCurve(_Report):
    """Plot the listed futures strip in contract quote units by expiry.

    Parameters
    ----------
    contracts : mapping of date to ValuationResult
        Contract expiries and marks for one underlying on a common valuation
        date. Request futures_price at pricing. Use one quote convention and
        currency throughout. Missing expiries are not interpolated into the data.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import MarketContext, PriceCurve
    >>> from finstack_quant.valuations.instruments import CommodityFuture, price_instrument
    >>> from finstack_quant import reporting
    >>> contract = CommodityFuture.example()
    >>> curve = PriceCurve(
    ...     contract.forward_curve_id,
    ...     "2025-01-02",
    ...     [(0, 100), (2, 98)],
    ...     kind="price",
    ...     day_count="act_365f",
    ...     interp="linear",
    ...     extrapolation="flat",
    ... )
    >>> mark = price_instrument(contract, MarketContext().insert(curve), "2025-01-02", metrics=["futures_price"])
    >>> ax = reporting.FuturesCurve({contract.expiry: mark}).plot(label="Iron ore", ax=Figure().subplots())
    >>> float(ax.lines[0].get_ydata()[0]) == mark["futures_price"]
    True
    """

    contracts: Mapping[date, ValuationResult]

    def __post_init__(self) -> None:
        object.__setattr__(self, "contracts", MappingProxyType(dict(self.contracts)))

    def _rows(self) -> list[dict[str, object]]:
        return [{"expiry": d, **_mark(v)} for d, v in self.contracts.items()]

    @property
    def plot(self) -> FuturesCurvePlots:
        """Access the FuturesCurvePlots helper for this snapshot.

        Does not raise.

        Returns:
            FuturesCurvePlots: Bound chart using the stored observations.
        """
        return FuturesCurvePlots(self)


@dataclass(frozen=True)
class FxForwardCurve(_Report):
    """Draw the outright FX forward term structure at contract maturities.

    Parameters
    ----------
    forwards : Sequence[FxForward]
        Contracts for one ordered currency pair at distinct maturities.
        Market rates use each contract's spot basis, any quoted spot and its
        discount curves. Contracted delivery rates do not affect the line.
    market : MarketContext
        Market with the domestic and foreign curves and FX quotes where needed.
    as_of : datetime.date or str
        Valuation date or ISO date used for every forward calculation.

    Examples:
    --------
    >>> from matplotlib.figure import Figure
    >>> from finstack_quant.core.market_data import DiscountCurve, MarketContext
    >>> from finstack_quant import reporting
    >>> from finstack_quant.valuations.instruments import FxForward
    >>> day = "2025-01-15"
    >>> market = MarketContext().insert(DiscountCurve.flat("USD-OIS", day, 0.04, "act_365f"))
    >>> _ = market.insert(DiscountCurve.flat("EUR-OIS", day, 0.02, "act_365f"))
    >>> strip = [
    ...     FxForward.example().to_builder().quoted_spot(1.10).maturity(d).build() for d in ["2025-03-15", "2025-09-15"]
    ... ]
    >>> ax = reporting.FxForwardCurve(strip, market, day).plot(ax=Figure().subplots())
    >>> ax.get_ylabel()
    'USD per EUR'
    """

    forwards: Sequence[FxForward]
    market: InitVar[MarketContext]
    as_of: DateLike
    rates: tuple[float, ...] = field(init=False)

    def __post_init__(self, market: MarketContext) -> None:
        object.__setattr__(self, "forwards", tuple(self.forwards))
        forwards = self.forwards

        pairs = {(f.base_currency, f.quote_currency) for f in forwards}
        if len(pairs) != 1:
            raise ValueError("Specify forwards for one ordered currency pair.")

        if len({f.maturity for f in forwards}) != len(forwards):
            raise ValueError("Supply distinct forward maturities.")
        object.__setattr__(self, "rates", tuple(f.market_forward_rate(market, self.as_of) for f in forwards))

    def _rows(self) -> list[dict[str, object]]:
        return [
            {
                "base": str(f.base_currency),
                "quote": str(f.quote_currency),
                "as_of": str(self.as_of),
                "maturity": f.maturity,
                "forward_rate": rate,
            }
            for f, rate in zip(self.forwards, self.rates, strict=True)
        ]

    @property
    def plot(self) -> FxForwardCurvePlots:
        """Access the FxForwardCurvePlots helper for this snapshot.

        Does not raise.

        Returns:
            FxForwardCurvePlots: Bound chart using the stored observations.
        """
        return FxForwardCurvePlots(self)
