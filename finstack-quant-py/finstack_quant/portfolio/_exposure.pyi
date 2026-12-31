"""Dated Philox exposure authoring and repricing over an admitted book."""

from __future__ import annotations

from collections.abc import Sequence
from datetime import date
from typing import Literal, NotRequired, TypedDict

from finstack_quant.valuations.instruments._instrument_input import _InstrumentInput
from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.margin import CsaSpec, ExposureProfile, NettingSetId
from finstack_quant.portfolio._container import Portfolio
from finstack_quant._wire.portfolio import ExposurePathSpec

class _RateExposureFactor(TypedDict):
    kind: Literal["rate"]
    state: int
    curve_kind: Literal["discount", "forward"]
    curve_id: str
    discount_curve_id: NotRequired[str | None]

class _FxExposureFactor(TypedDict):
    kind: Literal["fx"]
    state: int
    base: str
    quote: str

class _EquityExposureFactor(TypedDict):
    kind: Literal["equity"]
    state: int
    price_id: str

class ExposureCashVm:
    """Cash variation-margin terms and the settled opening balance.

    Examples
    --------
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.margin import CsaSpec
    >>> from finstack_quant.portfolio import ExposureCashVm
    >>> vm = ExposureCashVm(terms=CsaSpec.usd_regulatory("USD-OIS"), opening_settled=Money(0, "USD"))
    """

    @staticmethod
    def from_json(json: str) -> ExposureCashVm:
        """Restore cash VM terms and the opening settled balance from canonical JSON.

        The exposure calculation validates the agreement, cash currency and call schedule.

        Parameters
        ----------
        json : str
            Compact JSON produced by :meth:`to_json`.

        Returns
        -------
        ExposureCashVm
            Restored cash VM terms and the opening settled balance with its original units and conventions.

        Raises
        ------
        ValueError
            If the JSON is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.portfolio import ExposureCashVm
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.margin import CsaSpec
        >>> vm = ExposureCashVm(terms=CsaSpec.usd_regulatory("USD-OIS"), opening_settled=Money(-200, "USD"))
        >>> ExposureCashVm.from_json(vm.to_json()).to_json() == vm.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize cash VM terms and the opening settled balance using the canonical wire representation.

        Returns
        -------
        str
            Compact JSON read by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Provide the reconstruction recipe for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's JSON loader and its single encoded argument.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __init__(self, *, terms: CsaSpec, opening_settled: Money) -> None:
        """Supply cash terms before the first scheduled path observation.

        Parameters
        ----------
        terms : CsaSpec
            Admitted bilateral agreement with recurring calls, same-currency
            eligible cash, settlement lag and a collateral interest curve.
        opening_settled : Money
            Opening cash balance in the agreement currency. Positive means
            held and negative means posted. The first observation precedes
            any modeled settlement from future calls.

        Raises
        ------
        TypeError
            If an argument is not the expected native wrapper.
        """

    @property
    def terms(self) -> CsaSpec:
        """Bilateral CSA collateral terms governing recurring cash VM calls.

        Returns
        -------
        CsaSpec
            CSA specification carrying currency, thresholds, minimum transfer
            amounts, settlement lag, and interest curve.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def opening_settled(self) -> Money:
        """Signed settled cash variation-margin balance at valuation start.

        Returns
        -------
        Money
            Agreement-currency cash balance where positive means held and
            negative means posted.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

class ExposureSimulationConfig:
    """Authored dated paths and market-factor mappings for one named netting set.

    Examples
    --------
    >>> from finstack_quant.margin import NettingSetId
    >>> from finstack_quant.portfolio import ExposureSimulationConfig
    >>> spec = ExposureSimulationConfig(
    ...     netting_set=NettingSetId.bilateral("DEALER", "AGREEMENT"),
    ...     netting_source_id="admitted-trades",
    ...     position_ids=["equity"],
    ...     dates=["2025-01-02", "2025-02-01"],
    ...     factors=[{"kind": "equity", "state": 0, "price_id": "AAPL-SPOT"}],
    ...     simulation={
    ...         "process": {"type": "gbm", "r": 0.03, "q": 0.0, "sigma": 0.2},
    ...         "scheme": "exact",
    ...         "use_parallel": False,
    ...         "antithetic": False,
    ...         "initial_state": [100.0],
    ...         "num_paths": 4,
    ...         "seed": "22",
    ...     },
    ... )
    """

    @staticmethod
    def from_json(json: str) -> ExposureSimulationConfig:
        """Restore the scoped simulation inputs from canonical JSON.

        The exposure calculation checks the admitted positions, process state and dated grid.

        Parameters
        ----------
        json : str
            Compact JSON produced by :meth:`to_json`.

        Returns
        -------
        ExposureSimulationConfig
            Restored the scoped simulation inputs with its original units and conventions.

        Raises
        ------
        ValueError
            If the JSON is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.portfolio import ExposureSimulationConfig
        >>> from finstack_quant.margin import NettingSetId
        >>> spec = ExposureSimulationConfig(
        ...     netting_set=NettingSetId.bilateral("DEALER", "AGREEMENT"),
        ...     netting_source_id="admitted-trades",
        ...     position_ids=["equity"],
        ...     dates=["2025-01-02", "2025-02-01"],
        ...     factors=[{"kind": "equity", "state": 0, "price_id": "AAPL-SPOT"}],
        ...     simulation={
        ...         "process": {"type": "gbm", "r": 0.03, "q": 0.0, "sigma": 0.2},
        ...         "scheme": "exact",
        ...         "use_parallel": False,
        ...         "antithetic": False,
        ...         "initial_state": [100.0],
        ...         "num_paths": 4,
        ...         "seed": "22",
        ...     },
        ... )
        >>> ExposureSimulationConfig.from_json(spec.to_json()).to_json() == spec.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize the scoped simulation inputs using the canonical wire representation.

        Returns
        -------
        str
            Compact JSON read by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Provide the reconstruction recipe for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's JSON loader and its single encoded argument.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __init__(
        self,
        *,
        netting_set: NettingSetId,
        netting_source_id: str,
        position_ids: Sequence[str],
        dates: Sequence[date | str],
        factors: Sequence[_RateExposureFactor | _FxExposureFactor | _EquityExposureFactor],
        simulation: ExposurePathSpec,
        cash_vm: ExposureCashVm | None = None,
    ) -> None:
        """Bind the market risk and the contractual scope of a simulation.

        Parameters
        ----------
        netting_set : NettingSetId
            Bilateral counterparty and agreement for every supplied position.
        netting_source_id : str
            Nonempty evidence identifier for the admitted scope and membership.
        position_ids : sequence of str
            Distinct position identifiers that must match the book exactly.
        dates : sequence of date or str
            Strictly increasing calendar dates starting at valuation.
        factors : sequence
            Exact market targets keyed by the process state index. Rates are
            successive moves in annual decimal rates. Equity and FX use
            positive market spot levels. FX units are quote per base currency.
        simulation : ExposurePathSpec
            Process, opening state, stream count and exact seed. It has no
            time grid: the process runs on ``dates`` as ACT/365 Fixed year
            fractions from the valuation date.
        cash_vm : ExposureCashVm or None
            Elected cash variation-margin terms. None selects uncollateralized
            exposure. The grid must contain each scheduled call and settlement
            through the final observation when cash terms are supplied.

        Raises
        ------
        TypeError
            If a wrapper or sequence is not the expected Python type.
        ValueError
            If an observation date, structured factor or simulation cannot be decoded.
        """

    @property
    def netting_set(self) -> NettingSetId:
        """Netting set scope identifying the counterparty and agreement.

        Returns
        -------
        NettingSetId
            Bilateral counterparty and agreement identifier for the simulated book slice.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def netting_source_id(self) -> str:
        """Audit evidence identifier for the admitted netting-set membership.

        Returns
        -------
        str
            Nonempty source identifier recording approval of the simulated trade scope.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def position_ids(self) -> list[str]:
        """Ordered portfolio position identifiers included in the simulation.

        Returns
        -------
        list[str]
            Distinct position identifiers matched against the evaluated portfolio.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def dates(self) -> list[date]:
        """Strictly ascending observation calendar dates for path simulation.

        Returns
        -------
        list[date]
            Simulation grid dates starting at the portfolio valuation date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def factors(self) -> list[_RateExposureFactor | _FxExposureFactor | _EquityExposureFactor]:
        """Market-factor mappings binding Monte Carlo states to market curves or spots.

        Returns
        -------
        list[_RateExposureFactor | _FxExposureFactor | _EquityExposureFactor]
            Wire dictionaries describing each simulated rate, FX, or equity factor target.

        Raises
        ------
        ValueError
            If the factor mapping records cannot be converted to Python objects.
        """
        ...

    @property
    def simulation(self) -> ExposurePathSpec:
        """Monte Carlo process, scheme, initial state, path count, and seed settings.

        Returns
        -------
        ExposurePathSpec
            Wire dictionary specifying the stochastic dynamics and random stream configuration.

        Raises
        ------
        ValueError
            If the path specification cannot be converted to Python objects.
        """
        ...

    @property
    def cash_vm(self) -> ExposureCashVm | None:
        """Optional cash variation-margin terms applied along simulated exposure paths.

        Returns
        -------
        ExposureCashVm | None
            Configured cash collateral terms, or ``None`` for uncollateralized exposure.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

def portfolio_exposure_profile(
    portfolio: Portfolio,
    market: MarketContext,
    pricing: FinstackConfig,
    spec: ExposureSimulationConfig,
) -> ExposureProfile:
    """Estimate expected exposure from signed book repricing at each path date.

    Parameters
    ----------
    portfolio : Portfolio
        Admitted book with signed quantities, valuation date and reporting currency.
    market : MarketContext
        Immutable opening prices, curves, fixings and FX for the whole book.
    pricing : FinstackConfig
        Valuation and conversion policy used for every trial market.
    spec : ExposureSimulationConfig
        Calendar observation grid, exact risk factor mappings, and eligible netting
        and optional cash collateral terms.

    Returns
    -------
    ExposureProfile
        Gross MtM, expected positive and negative exposure and complete path
        counts, source fingerprint and reporting currency. Expected exposures
        reflect settled collateral if cash VM is selected.

    Raises
    ------
    PortfolioError
        If a path, scenario, quote identity or netting selection fails.
    KeyError
        If a required valuation observation is missing.
    ValueError
        If the factor basis or calendar grid cannot be admitted.
    RuntimeError
        If instrumental pricing or currency conversion fails.

    Examples
    --------
    >>> from finstack_quant.core.config import FinstackConfig
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.margin import NettingSetId
    >>> from finstack_quant.portfolio import ExposureSimulationConfig, Portfolio, Position, portfolio_exposure_profile
    >>> from finstack_quant.valuations.instruments import Equity
    >>> market = MarketContext()
    >>> _ = market.insert_price("AAPL-SPOT", 100.0, "USD")
    >>> book = Portfolio.builder("short", "USD", "2025-01-02").position(Position("short", Equity.example(), -1)).build()
    >>> spec = ExposureSimulationConfig(
    ...     netting_set=NettingSetId.bilateral("DEALER", "AGREEMENT"),
    ...     netting_source_id="approval",
    ...     position_ids=["short"],
    ...     dates=["2025-01-02", "2025-02-01"],
    ...     factors=[{"kind": "equity", "state": 0, "price_id": "AAPL-SPOT"}],
    ...     simulation={
    ...         "process": {"type": "gbm", "r": 0.0, "q": 0.0, "sigma": 0.0},
    ...         "scheme": "exact",
    ...         "use_parallel": False,
    ...         "antithetic": False,
    ...         "initial_state": [100.0],
    ...         "num_paths": 4,
    ...         "seed": "22",
    ...     },
    ... )
    >>> portfolio_exposure_profile(book, market, FinstackConfig(), spec).epe
    [0.0, 0.0]
    """

def instrument_exposure_profile(
    instrument: _InstrumentInput,
    currency: Currency | str,
    market: MarketContext,
    pricing: FinstackConfig,
    spec: ExposureSimulationConfig,
) -> ExposureProfile:
    """Estimate dated expected exposure at one instrument's contractual size.

    Parameters
    ----------
    instrument : _InstrumentInput
        Typed Finstack instrument or validated envelope to reprice as one position.
    currency : Currency | str
        Selected reporting currency or its ISO 4217 code.
    market : MarketContext
        Immutable opening market and pricing observations.
    pricing : FinstackConfig
        Valuation and conversion policy used on every path.
    spec : ExposureSimulationConfig
        Complete dated path request. Its single position ID must equal the instrument ID.

    Returns
    -------
    ExposureProfile
        Complete dated means and exposure moments in the reporting currency.

    Raises
    ------
    TypeError
        If the host instrument does not expose the required representation.
    PortfolioError
        If valuation of the admitted instrument or its netting scope fails.
    KeyError
        If a pricing observation is missing.
    ValueError
        If the supplied instrument, currency or simulation cannot be admitted.
    RuntimeError
        If pricing or model calculations fail.

    Examples
    --------
    >>> from finstack_quant.core.config import FinstackConfig
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.margin import NettingSetId
    >>> from finstack_quant.portfolio import ExposureSimulationConfig, instrument_exposure_profile
    >>> from finstack_quant.valuations.instruments import Equity
    >>> instrument = Equity.example()
    >>> market = MarketContext()
    >>> _ = market.insert_price("AAPL-SPOT", 100.0, "USD")
    >>> spec = ExposureSimulationConfig(
    ...     netting_set=NettingSetId.bilateral("DEALER", "AGREEMENT"),
    ...     netting_source_id="approval",
    ...     position_ids=[instrument.id],
    ...     dates=["2025-01-02", "2025-02-01"],
    ...     factors=[{"kind": "equity", "state": 0, "price_id": "AAPL-SPOT"}],
    ...     simulation={
    ...         "process": {"type": "gbm", "r": 0.0, "q": 0.0, "sigma": 0.0},
    ...         "scheme": "exact",
    ...         "use_parallel": False,
    ...         "antithetic": False,
    ...         "initial_state": [100.0],
    ...         "num_paths": 4,
    ...         "seed": "22",
    ...     },
    ... )
    >>> instrument_exposure_profile(instrument, "USD", market, FinstackConfig(), spec).ene
    [0.0, 0.0]
    """
