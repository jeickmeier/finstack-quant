"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/monte_carlo/pricers.rs``."""

from __future__ import annotations
from typing import Any
from finstack_quant._wire.models import AsianMcSettings, LsmcSettings, PathRequest, SobolProfile, TimeGridSpec
from finstack_quant.core.currency import Currency
from finstack_quant.models._closed_form import OptionMarketParams
from finstack_quant.models.monte_carlo._results import LrmGreeks, LsmcResult, MonteCarloResult

class EuropeanPricer:
    """
    European-option Monte Carlo pricer under GBM (exact time-stepping).

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer
    >>> EuropeanPricer(num_paths=1000, seed=1, use_parallel=False, antithetic=False).price_gbm(
    ...     {
    ...         "spot": 100,
    ...         "strike": 100,
    ...         "rate": 0.05,
    ...         "dividend_yield": 0.0,
    ...         "volatility": 0.2,
    ...         "time_to_expiry": 1.0,
    ...         "option_type": "call",
    ...     },
    ...     {"type": "times", "times": [0.0, 1.0]},
    ...     currency="USD",
    ... ).estimate.num_paths
    1000
    """

    def __init__(
        self,
        num_paths: int,
        seed: int,
        use_parallel: bool,
        antithetic: bool,
    ) -> None:
        """
        Create a European-option pricer.

        Parameters
        ----------
        num_paths : int
            Independent estimators in ``[2, 10_000_000]``. Count each pair once.
        seed : int
            Unsigned 64-bit root seed for Philox streams.
        use_parallel : bool
            Request deterministic reduction on native threads.
        antithetic : bool
            Average an ordinary and a reflected leg per estimator.

        Raises
        ------
        TypeError
            If a path count or seed is a Boolean or lacks the integer index protocol.
        OverflowError
            If the count is outside the unsigned platform range or the seed
            is outside the unsigned 64-bit range.
        ValueError
            If the path count is outside the supported budget.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> EuropeanPricer(500, 9, False, False).seed
        9
        """
        ...

    @property
    def num_paths(self) -> int:
        """
        Number of Monte Carlo paths this pricer will simulate.

        Returns
        -------
        int
            Number of Monte Carlo paths.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> EuropeanPricer(1234, 42, False, False).num_paths
        1234
        """
        ...

    @property
    def seed(self) -> int:
        """
        Seed value used for path generation.

        Returns
        -------
        int
            Seed value used for path generation.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> EuropeanPricer(seed=55, num_paths=100_000, use_parallel=False, antithetic=False).seed
        55
        """
        ...

    @property
    def use_parallel(self) -> bool:
        """
        Whether path accumulation runs on the rayon pool.

        Returns
        -------
        bool
            Parallel flag as passed to ``__init__``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def antithetic(self) -> bool:
        """
        Report the coupling used within each estimator.

        Returns
        -------
        bool
            True when an ordinary and a reflected path are averaged.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def price_gbm(
        self,
        market: OptionMarketParams | dict[str, Any],
        time_grid: TimeGridSpec,
        currency: Currency | str,
        capture: PathRequest | None = None,
    ) -> MonteCarloResult:
        """
        Price a European option under exact GBM on an explicit grid.

        Parameters
        ----------
        market : OptionMarketParams or dict
            Positive ``spot`` and ``strike`` in quote currency, continuous annual
            ``rate`` and ``dividend_yield`` as decimals, positive ``time_to_expiry``
            in years and ``option_type`` of ``"call"`` or ``"put"``. Annualized
            decimal ``volatility`` must be nonnegative.
        time_grid : TimeGridSpec
            Supply ``type="uniform"`` with ``expiry`` and positive ``num_steps``
            or ``type="times"`` with strictly increasing ``times`` in years.
            Start at zero and end at the market expiry. One step suffices
            for an exact terminal GBM draw.
        currency : Currency or str
            Currency or ISO currency code for the price.
        capture : PathRequest, optional
            Physical paths to observe. Use ``{"mode": "all"}`` or supply ``"mode": "sample"``,
            an exact positive ``count`` and a decimal-string ``seed`` for selection.
            Omit to keep capture disabled. See ``finstack_quant.models.capture``.

        Returns
        -------
        MonteCarloResult
            Full-run estimate and optional capture. The estimate includes price, standard error, 95% confidence interval and path counts.

        Raises
        ------
        ValueError
            If the market, grid, currency or payoff is invalid, the grid ends
            away from expiry, or the run exceeds a simulation budget.
        TypeError
            If a supplied currency is neither a string nor a Currency instance.
        RuntimeError
            If a numerical failure prevents estimation.

        Sources
        -------
        - docs/REFERENCES.md#fixed-budget-monte-carlo-pricing-and-estimation

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> market = dict(
        ...     spot=100,
        ...     strike=100,
        ...     rate=0.04,
        ...     dividend_yield=0.01,
        ...     volatility=0.25,
        ...     time_to_expiry=1.0,
        ...     option_type="call",
        ... )
        >>> grid = {"type": "times", "times": [0.0, 1.0]}
        >>> result = EuropeanPricer(2000, 7, False, False).price_gbm(market, grid, currency="USD")
        >>> result.estimate.num_paths
        2000
        """
        ...

class PathDependentPricer:
    """
    Path-dependent Monte Carlo pricer (Asian-style exotics on GBM).

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import PathDependentPricer
    >>> PathDependentPricer(600, 2, False, False).price_asian(
    ...     {
    ...         "spot": 100,
    ...         "strike": 100,
    ...         "rate": 0.05,
    ...         "dividend_yield": 0.0,
    ...         "volatility": 0.2,
    ...         "time_to_expiry": 1.0,
    ...         "option_type": "call",
    ...     },
    ...     {
    ...         "time_grid": {"type": "times", "times": [0.0, 0.25, 1.0]},
    ...         "averaging": "arithmetic",
    ...         "fixings": [{"step": 1, "multiplier": 1.0}, {"step": 2, "multiplier": 1.0}],
    ...         "history": [],
    ...     },
    ...     currency="USD",
    ... ).estimate.num_paths
    600
    """

    def __init__(
        self,
        num_paths: int | None = None,
        seed: int | None = None,
        use_parallel: bool | None = None,
        antithetic: bool | None = None,
        sobol: SobolProfile | None = None,
    ) -> None:
        """
        Create a path-dependent pricer.

        Parameters
        ----------
        num_paths : int, optional
            Independent Philox estimators or total Sobol points in
            ``[2, 10_000_000]``. Antithetic pairs count once. Required unless supplied by a Sobol profile.
        seed : int, optional
            Stream seed. Required unless supplied by a Sobol profile.
        use_parallel : bool, optional
            Request threaded execution. Required for Philox. Omit for Sobol, which rejects True.
        antithetic : bool, optional
            Pair each path with its sign-flipped counterpart. Required for Philox. Omit for Sobol, which rejects True.
        sobol : SobolProfile, optional
            Serial Sobol sampling for Asian GBM on 1 to 40 intervals. Supply a
            decimal-string seed, 2 to 16 replicates, a positive power of two
            points per replicate, and construction ``"chronological"`` or
            ``"brownian_bridge"``. The product is capped at 10,000,000.
            A repeated seed or path budget must agree. Omission selects Philox.

        Raises
        ------
        TypeError
            If a path count or seed is a Boolean or lacks the integer index protocol.
        OverflowError
            If the count is outside the unsigned platform range or the seed
            is outside the unsigned 64-bit range.
        ValueError
            For an invalid path budget or Sobol profile, missing Philox controls,,
            or conflicting settings for a Sobol run.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import PathDependentPricer
        >>> PathDependentPricer(100, 1, use_parallel=True, antithetic=False).num_paths
        100
        >>> PathDependentPricer(
        ...     sobol={
        ...         "seed": "0",
        ...         "replicates": 3,
        ...         "points_per_replicate": 64,
        ...         "construction": "brownian_bridge",
        ...     }
        ... ).num_paths
        192
        """
        ...

    def price_asian(
        self,
        market: OptionMarketParams | dict[str, Any],
        settings: AsianMcSettings,
        currency: Currency | str,
        capture: PathRequest | None = None,
    ) -> MonteCarloResult:
        """
        Price an arithmetic or geometric Asian option under GBM.

        Parameters
        ----------
        market : OptionMarketParams or dict
            Positive ``spot`` and ``strike`` in quote currency, continuous annual
            ``rate`` and ``dividend_yield`` as decimals, positive ``time_to_expiry``
            in years and ``option_type`` of ``"call"`` or ``"put"``. Annualized
            decimal ``volatility`` must be nonnegative.
        settings : AsianMcSettings
            Supply a ``time_grid`` in years from zero to expiry, either uniform
            with positive ``num_steps`` or explicit increasing ``times``. Choose
            ``averaging`` of ``"arithmetic"`` or ``"geometric"``. Each row of
            ``fixings`` contributes spot at its grid ``step`` times its positive
            ``multiplier``. Steps are nondecreasing and tied rows count separately.
            Supply finite prior observations in strike units as ``history``.
            Use ``[]`` for no history. Geometric averaging requires nonnegative
            levels. A zero level gives a zero geometric average.
            Step zero is the initial spot. Use empty ``fixings`` only when
            the full average is already observed.
        currency : Currency or str
            Currency or ISO currency code for the price.
        capture : PathRequest, optional
            Physical paths to observe. Use ``{"mode": "all"}`` or supply ``"mode": "sample"``,
            an exact positive ``count`` and a decimal-string ``seed`` for selection.
            Omit to keep capture disabled. See ``finstack_quant.models.capture``.

        Returns
        -------
        MonteCarloResult
            Full-run estimate, sampling design, path counts and optional capture. With Sobol,
            only the descriptive sample standard deviation of replicate means
            is available in ``sampling``. Standard error and confidence bounds
            are None.

        Raises
        ------
        ValueError
            If the market, grid, currency or payoff is invalid, the grid ends
            away from expiry, or the run exceeds a simulation budget.
        TypeError
            If a supplied currency is neither a string nor a Currency instance.
        RuntimeError
            If a numerical failure prevents estimation.

        Sources
        -------
        - docs/REFERENCES.md#discrete-asian-payoff-and-settlement

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import PathDependentPricer
        >>> market = dict(
        ...     spot=100,
        ...     strike=100,
        ...     rate=0.04,
        ...     dividend_yield=0.01,
        ...     volatility=0.25,
        ...     time_to_expiry=1.0,
        ...     option_type="call",
        ... )
        >>> settings = {
        ...     "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 12},
        ...     "averaging": "arithmetic",
        ...     "fixings": [{"step": i, "multiplier": 1.0} for i in range(1, 13)],
        ...     "history": [],
        ... }
        >>> result = PathDependentPricer(2000, 7, False, False).price_asian(market, settings, currency="USD")
        >>> result.estimate.num_paths
        2000
        """
        ...

    def price_with_lrm_greeks(
        self,
        market: OptionMarketParams | dict[str, Any],
        settings: AsianMcSettings,
        currency: Currency | str,
    ) -> LrmGreeks:
        """
        Estimate an Asian option price and likelihood-ratio delta and vega on the same GBM paths.

        Supply explicit ``num_paths``, ``seed``, ``use_parallel`` and ``antithetic``
        at construction. Paths are streamed. Each antithetic pair contributes one observation to
        the price and each Greek, with standard errors computed across pairs.

        Parameters
        ----------
        market : OptionMarketParams or dict
            Positive ``spot`` and ``strike`` in quote currency, continuous annual
            ``rate`` and ``dividend_yield`` as decimals, positive ``time_to_expiry``
            in years and ``option_type`` of ``"call"`` or ``"put"``. Annualized
            decimal ``volatility`` must be positive.
        settings : AsianMcSettings
            Supply a ``time_grid`` in years from zero to expiry, either uniform
            with positive ``num_steps`` or explicit increasing ``times``. Choose
            ``averaging`` of ``"arithmetic"`` or ``"geometric"``. Each row of
            ``fixings`` contributes spot at its grid ``step`` times its positive
            ``multiplier``. Steps are nondecreasing and tied rows count separately.
            Supply finite prior observations in strike units as ``history``.
            Use ``[]`` for no history. Geometric averaging requires nonnegative
            levels. A zero level gives a zero geometric average.
            At least one fixing is required and all steps must be positive.
        currency : Currency or str
            Required settlement currency or ISO currency code.

        Returns
        -------
        LrmGreeks
            Discounted price, delta per unit of spot and vega per 1.0 of decimal
            annualized volatility, each with a standard error and 95% confidence interval.

        Raises
        ------
        ValueError
            If the market, grid, currency or payoff is invalid, the grid ends
            away from expiry, or the run exceeds a simulation budget.
            Omitted run controls, Sobol sampling, Brownian bridges and zero volatility are unsupported for these Greeks.
        TypeError
            If a supplied currency is neither a string nor a Currency instance.
        RuntimeError
            If a numerical failure prevents estimation.

        Sources
        -------
        - docs/REFERENCES.md#gbm-likelihood-ratio-delta-and-vega

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import PathDependentPricer
        >>> market = dict(
        ...     spot=100,
        ...     strike=100,
        ...     rate=0.04,
        ...     dividend_yield=0.01,
        ...     volatility=0.25,
        ...     time_to_expiry=1.0,
        ...     option_type="call",
        ... )
        >>> settings = {
        ...     "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 12},
        ...     "averaging": "arithmetic",
        ...     "fixings": [{"step": i, "multiplier": 1.0} for i in range(1, 13)],
        ...     "history": [],
        ... }
        >>> result = PathDependentPricer(2000, 7, False, False).price_with_lrm_greeks(market, settings, "USD")
        >>> result.delta.num_paths
        2000
        """
        ...

    @property
    def num_paths(self) -> int:
        """
        Configured Philox estimator count or total Sobol point count.

        Returns
        -------
        int
            Number of Monte Carlo paths.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import PathDependentPricer
        >>> PathDependentPricer(777, 42, False, False).num_paths
        777
        """
        ...

    @property
    def seed(self) -> int:
        """
        Seed value used for path generation.

        Returns
        -------
        int
            Seed value used for path generation.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import PathDependentPricer
        >>> PathDependentPricer(seed=44, num_paths=100_000, use_parallel=False, antithetic=False).seed
        44
        """
        ...

    @property
    def use_parallel(self) -> bool:
        """
        Whether path generation runs on the rayon pool.

        Returns
        -------
        bool
            Parallel flag. This accessor does not raise.
        """
        ...

    @property
    def antithetic(self) -> bool:
        """
        Whether each path is paired with its sign-flipped counterpart.

        Returns
        -------
        bool
            Antithetic flag. This accessor does not raise.
        """
        ...

    @property
    def sobol(self) -> SobolProfile | None:
        """Read the explicit Sobol sampling profile.

        Returns
        -------
        SobolProfile or None
            Seed, replicate count, block size and construction, or None for Philox.
            This accessor does not raise.
        """
        ...

class LsmcPricer:
    """Fit a GBM exercise policy and value it on independent Philox streams.

    The holder can exercise a unit cash-settled option at each positive
    grid time and optionally at origin. A strict win over continuation
    triggers exercise. Training uses powers of (spot - strike) / strike.
    A date with fewer eligible groups than max(2, degree + 1) is skipped.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import LsmcPricer
    >>> pricer = LsmcPricer({
    ...     "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 4},
    ...     "exercise_at_start": True,
    ...     "training_paths": 128,
    ...     "num_paths": 128,
    ...     "currency": "USD",
    ... })
    >>> put = {
    ...     "spot": 100,
    ...     "strike": 100,
    ...     "rate": 0.05,
    ...     "dividend_yield": 0.0,
    ...     "volatility": 0.2,
    ...     "time_to_expiry": 1.0,
    ...     "option_type": "put",
    ... }
    >>> pricer.price_american(put).pricing_start
    128
    >>> pricer.price_american_unbiased(put, 256).pricing_start
    256
    """

    def __init__(self, settings: LsmcSettings) -> None:
        """Set exercise dates, reporting currency, sample sizes and fit controls.

        Parameters
        ----------
        settings : LsmcSettings
            Three keys describe the contract and are required: ``time_grid``
            (a uniform grid or strictly increasing model years from zero),
            ``exercise_at_start`` (whether the holder may exercise
            immediately) and ``currency`` (ISO code). The rest are numerical
            settings with defaults: ``training_paths`` and ``num_paths``
            (20,000 independent groups each, 2 to 10 million), ``seed``
            (``"42"``, a decimal string), ``antithetic`` (true),
            ``use_parallel`` (true; the result does not depend on it),
            ``basis_degree`` (3, from 0 to 4), ``rank_tolerance`` (1e-10, the
            strict minimum singular-value ratio in (0, 1)) and
            ``max_iterations`` (100, the positive SVD iteration budget).

        Raises
        ------
        ValueError
            For invalid settings, over 100000 steps, more than 64 million
            stored spots per stage or a workspace above 512 million bytes.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import LsmcPricer
        >>> pricer = LsmcPricer({
        ...     "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 4},
        ...     "exercise_at_start": True,
        ...     "training_paths": 128,
        ...     "num_paths": 128,
        ...     "currency": "USD",
        ... })
        >>> pricer.num_paths
        128
        """
        ...

    @property
    def training_paths(self) -> int:
        """Read the requested training size.

        Returns
        -------
        int
            Independent groups reserved for fitting the policy.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def num_paths(self) -> int:
        """Read the requested pricing size.

        Returns
        -------
        int
            Independent groups reserved for pricing the frozen policy.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def seed(self) -> int:
        """Read the root Philox seed.

        Returns
        -------
        int
            Unsigned integer shared by disjoint training and pricing streams.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def antithetic(self) -> bool:
        """Read the antithetic sampling flag.

        Returns
        -------
        bool
            True if each independent group contains two reflected paths.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def use_parallel(self) -> bool:
        """Read the native execution mode.

        Returns
        -------
        bool
            True if path generation may use the native thread pool.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def basis_degree(self) -> int:
        """Read the maximum polynomial degree.

        Returns
        -------
        int
            Highest strike-centered power, from zero through four.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def price_american(
        self, market: OptionMarketParams | dict[str, Any], capture: PathRequest | None = None
    ) -> LsmcResult:
        """Price on the streams immediately after the training groups.

        Parameters
        ----------
        market : OptionMarketParams or dict
            Positive spot and strike in the configured currency, annual
            continuous rate and yield in decimals, nonnegative annual decimal
            volatility, expiry in years matching the grid and call or put direction.
        capture : PathRequest, optional
            Physical paths to observe. Use ``{"mode": "all"}`` or supply ``"mode": "sample"``,
            an exact positive ``count`` and a decimal-string ``seed`` for selection.
            Omit to keep capture disabled. See ``finstack_quant.models.capture``.

        Returns
        -------
        LsmcResult
            Held-out value of the fitted policy, training diagnostics and
            sampling error conditional on that policy. The policy may be
            suboptimal. Zero volatility gives a deterministic exercise date.

        Raises
        ------
        ValueError
            For inconsistent inputs, a failed regression or numerical overflow.
        """
        ...

    def price_american_unbiased(
        self, market: OptionMarketParams | dict[str, Any], pricing_start: int, capture: PathRequest | None = None
    ) -> LsmcResult:
        """Price the fitted policy on an explicit range of held-out streams.

        Parameters
        ----------
        market : OptionMarketParams or dict
            Positive spot and strike in the configured currency, annual
            continuous rate and yield in decimals, nonnegative annual decimal
            volatility, expiry in years matching the grid and call or put direction.
        pricing_start : int
            First pricing stream ID under the configured seed. The range
            must exclude all training streams and fit in unsigned 64-bit IDs.
        capture : PathRequest, optional
            Physical paths to observe. Use ``{"mode": "all"}`` or supply ``"mode": "sample"``,
            an exact positive ``count`` and a decimal-string ``seed`` for selection.
            Omit to keep capture disabled. See ``finstack_quant.models.capture``.

        Returns
        -------
        LsmcResult
            Held-out value of the fitted policy, training diagnostics and
            sampling error conditional on that policy. The policy may be
            suboptimal. Zero volatility gives a deterministic exercise date.

        Raises
        ------
        TypeError
            If the starting ID is a Boolean or lacks the integer index protocol.
        ValueError
            For inconsistent inputs, a failed regression or numerical overflow.
            Overlapping or overflowing stream intervals also fail.
        OverflowError
            If the starting ID is outside the unsigned 64-bit range.
        """
        ...
