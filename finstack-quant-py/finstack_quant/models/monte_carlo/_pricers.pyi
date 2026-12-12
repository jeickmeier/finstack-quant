"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/monte_carlo/pricers.rs``."""

from __future__ import annotations
from typing import Any, Literal
from finstack_quant._wire.models import AsianMcSettings, TimeGridSpec
from finstack_quant.core.currency import Currency
from finstack_quant.models._closed_form import OptionMarketParams
from finstack_quant.models.monte_carlo._results import LrmGreeks, LsmcResult, MoneyEstimate

class EuropeanPricer:
    """
    European-option Monte Carlo pricer under GBM (exact time-stepping).

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer
    >>> EuropeanPricer(num_paths=1000, seed=1).price_gbm(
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
    ... ).num_paths
    1000
    """

    def __init__(
        self,
        num_paths: int | None = None,
        seed: int | None = None,
        use_parallel: bool | None = None,
    ) -> None:
        """
        Create a European-option pricer.

        Parameters
        ----------
        num_paths : int, optional
            Independent path count in ``[2, 10_000_000]``. Defaults to the
            registry default (``100_000``).
        seed : int, optional
            RNG seed. Defaults to the registry default (``42``).
        use_parallel : bool, optional
            Parallel accumulation flag. Defaults to the registry default.

        Raises
        ------
        ValueError
            If the path count is less than two or embedded defaults cannot be loaded.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> EuropeanPricer(500, 9).seed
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
        >>> EuropeanPricer(1234).num_paths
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
        >>> EuropeanPricer(seed=55).seed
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

    def price_gbm(
        self,
        market: OptionMarketParams | dict[str, Any],
        time_grid: TimeGridSpec,
        currency: Currency | str | None = None,
    ) -> MoneyEstimate:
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
        currency : Currency or str, optional
            Currency or ISO currency code for the price. Defaults to USD.

        Returns
        -------
        MoneyEstimate
            Discounted price, standard error, 95% confidence interval and path counts.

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
        >>> result = EuropeanPricer(2000, 7).price_gbm(market, grid)
        >>> result.num_paths
        2000
        """
        ...

class PathDependentPricer:
    """
    Path-dependent Monte Carlo pricer (Asian-style exotics on GBM).

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import PathDependentPricer
    >>> PathDependentPricer(600, 2).price_asian(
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
    ... ).num_paths
    600
    """

    def __init__(
        self,
        num_paths: int | None = None,
        seed: int | None = None,
        use_parallel: bool | None = None,
        antithetic: bool | None = None,
        use_sobol: bool | None = None,
        use_brownian_bridge: bool | None = None,
    ) -> None:
        """
        Create a path-dependent pricer.

        Parameters
        ----------
        num_paths : int, optional
            Path budget in ``[2, 10_000_000]``. Without Sobol, counts independent
            estimators, with each antithetic pair counted once; with Sobol,
            counts points across independent scrambles. Defaults to the registry default.
        seed : int, optional
            RNG seed. Defaults to the registry default.
        use_parallel : bool, optional
            Parallel accumulation flag. Defaults to the registry default.
            Incompatible with ``use_sobol=True``.
        antithetic : bool, optional
            Pair each path with its sign-flipped counterpart. Defaults to the
            registry default.
        use_sobol : bool, optional
            Drive paths from a Sobol quasi-random sequence. Enabling Sobol
            also switches on the Brownian bridge unless
            ``use_brownian_bridge`` is passed explicitly. Defaults to the
            registry default.
        use_brownian_bridge : bool, optional
            Build paths by Brownian bridge. Requires Sobol sampling and
            defaults to true with Sobol and false otherwise.

        Raises
        ------
        ValueError
            If the path budget is less than two, embedded defaults cannot be loaded, or
            the configuration combines Sobol with parallel execution or
            antithetic variates, or requests a Brownian bridge without Sobol.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import PathDependentPricer
        >>> PathDependentPricer(100, 1, use_parallel=True).num_paths
        100
        >>> PathDependentPricer(100, 1, use_parallel=False, use_sobol=True).use_brownian_bridge
        True
        """
        ...

    def price_asian(
        self,
        market: OptionMarketParams | dict[str, Any],
        settings: AsianMcSettings,
        currency: Currency | str | None = None,
    ) -> MoneyEstimate:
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
        currency : Currency or str, optional
            Currency or ISO currency code for the price. Defaults to USD.

        Returns
        -------
        MoneyEstimate
            Discounted price, standard error, 95% confidence interval and path counts.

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
        >>> result = PathDependentPricer(2000, 7).price_asian(market, settings)
        >>> result.num_paths
        2000
        """
        ...

    def price_with_lrm_greeks(
        self,
        market: OptionMarketParams | dict[str, Any],
        settings: AsianMcSettings,
        currency: Currency | str | None = None,
    ) -> LrmGreeks:
        """
        Estimate an Asian option price and likelihood-ratio delta and vega on the same GBM paths.

        Paths are streamed. Each antithetic pair contributes one observation to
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
        currency : Currency or str, optional
            Currency or ISO currency code for the price. Defaults to USD.

        Returns
        -------
        LrmGreeks
            Discounted price, delta per unit of spot and vega per volatility
            point (0.01), each with a standard error and 95% confidence interval.

        Raises
        ------
        ValueError
            If the market, grid, currency or payoff is invalid, the grid ends
            away from expiry, or the run exceeds a simulation budget.
            Sobol sampling, Brownian bridges and zero volatility are unsupported for these Greeks.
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
        >>> result = PathDependentPricer(2000, 7).price_with_lrm_greeks(market, settings)
        >>> result.delta.num_paths
        2000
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
        >>> from finstack_quant.models.monte_carlo import PathDependentPricer
        >>> PathDependentPricer(777).num_paths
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
        >>> PathDependentPricer(seed=44).seed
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
    def use_sobol(self) -> bool:
        """
        Whether paths are driven by a Sobol quasi-random sequence.

        Returns
        -------
        bool
            Sobol flag. This accessor does not raise.
        """
        ...

    @property
    def use_brownian_bridge(self) -> bool:
        """
        Whether Brownian-bridge construction is enabled (Sobol only).

        Returns
        -------
        bool
            Brownian-bridge flag. This accessor does not raise.
        """
        ...

class LsmcPricer:
    """
    Longstaff–Schwartz Monte Carlo pricer for Bermudan options under GBM.

    Exercise is decided on the discrete grid ``1..=num_steps``, not as a
    continuous American. Immediate exercise at valuation (``t = 0``) floors
    the reported price at intrinsic.

    Independent paths must be in ``[1, 10_000_000]`` and time steps in
    ``[1, 100_000]``. Each pricing pass retains at most ``64_000_000`` spot
    values, including time zero and both rows of every antithetic pair:
    ``num_paths * (2 if antithetic else 1) * (num_steps + 1)``. Construction
    checks the storage limit without antithetic partners; pricing checks
    the selected pairing before allocating paths.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import LsmcPricer
    >>> LsmcPricer(300, 0, num_steps=10).price_american({
    ...     "spot": 100,
    ...     "strike": 100,
    ...     "rate": 0.05,
    ...     "dividend_yield": 0.0,
    ...     "volatility": 0.3,
    ...     "time_to_expiry": 1.0,
    ...     "option_type": "put",
    ... }).estimate.num_paths
    300
    """

    def __init__(
        self,
        num_paths: int | None = None,
        seed: int | None = None,
        use_parallel: bool | None = None,
        num_steps: int | None = None,
        basis: Literal["laguerre", "polynomial", "normalized_polynomial"] | None = None,
        basis_degree: int | None = None,
        antithetic: bool | None = None,
    ) -> None:
        """
        Create a Longstaff–Schwartz Monte Carlo pricer for early exercise.

        Parameters
        ----------
        num_paths : int, optional
            Independent path count in ``[2, 10_000_000]``. Defaults to the
            registry default; subject to the retained-storage limit above.
        seed : int, optional
            RNG seed. Defaults to the registry default.
        use_parallel : bool, optional
            Parallel path generation flag. Defaults to the registry default.
        num_steps : int, optional
            Time-grid steps and exercise dates in ``[1, 100_000]``. Defaults
            to the registry value; subject to the retained-storage limit above.
        basis : str, optional
            Regression basis family. One of ``"laguerre"``,
            ``"polynomial"``, or ``"normalized_polynomial"``. Defaults to
            the registry default.
        basis_degree : int, optional
            Polynomial/Laguerre degree. Defaults to the registry default.
            Must be positive; for ``"laguerre"`` it must additionally be
            in ``[1, 4]``.
        antithetic : bool, optional
            Pair each path with its sign-flipped counterpart (``Z`` and
            ``-Z``). Defaults to the registry default (``True``). Both rows
            count toward the retained-storage limit when pricing.

        Raises
        ------
        ValueError
            If ``basis`` is not a recognized family or ``basis_degree`` is
            out of range; the independent path or step count is outside the
            documented range; or the paths without antithetic partners exceed
            ``64_000_000`` retained spot values including time zero.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import LsmcPricer
        >>> LsmcPricer(50, 3).num_paths
        50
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
        """
        ...

    @property
    def use_parallel(self) -> bool:
        """
        Whether path generation runs on the rayon pool.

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
        Whether each path is paired with its sign-flipped counterpart.

        Returns
        -------
        bool
            Antithetic flag as passed to ``__init__`` or the registry default.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def basis(self) -> str:
        """
        Regression basis family name.

        Returns
        -------
        str
            One of ``"laguerre"``, ``"polynomial"``,
            ``"normalized_polynomial"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def basis_degree(self) -> int:
        """
        Configured polynomial/Laguerre degree.

        Returns
        -------
        int
            Degree value used in the regression basis.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def price_american(
        self,
        market: OptionMarketParams | dict[str, Any],
        num_steps: int | None = None,
        currency: Currency | str | None = None,
        basis: Literal["laguerre", "polynomial", "normalized_polynomial"] | None = None,
        basis_degree: int | None = None,
    ) -> LsmcResult:
        """
        Price a Bermudan option via LSMC on the grid ``1..=num_steps``.

        Immediate exercise at valuation floors the reported price at
        contractual intrinsic value. If that floor binds, sampling errors
        still describe the path estimate and the interval includes the reported price.

        Parameters
        ----------
        market : dict
            Serde form of the Rust ``OptionMarketParams``, as a dict. Every
            key is required: ``spot`` (spot level at time 0) and
            ``strike`` (same units); ``rate`` (continuously compounded
            risk-free rate, decimal); ``dividend_yield`` (continuous dividend
            yield, decimal); ``volatility`` (annualized GBM volatility,
            decimal); ``time_to_expiry`` (years); ``option_type`` (``"call"``
            or ``"put"``).
        num_steps : int, optional
            Per-call exercise-grid override in ``[1, 100_000]``; defaults to
            the instance ``num_steps``. Subject to the retained-storage limit
            described by :class:`LsmcPricer`.
        currency : Currency | str | None, optional
            Currency instance or ISO currency code. Defaults to USD.
        basis : str, optional
            Per-call override of the regression basis family; defaults to
            the instance ``basis``.
        basis_degree : int, optional
            Per-call override of the basis degree; defaults to the instance
            ``basis_degree``.

        Returns
        -------
        LsmcResult
            Fitted-policy price and training exercise diagnostics.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import LsmcPricer
        >>> LsmcPricer(200, 0, num_steps=8).price_american({
        ...     "spot": 100,
        ...     "strike": 100,
        ...     "rate": 0.05,
        ...     "dividend_yield": 0.0,
        ...     "volatility": 0.25,
        ...     "time_to_expiry": 1.0,
        ...     "option_type": "put",
        ... }).estimate.num_paths
        200

        Raises
        ------
        ValueError
            If ``market`` has an unknown or missing key or a wrongly typed value, or ``strike`` is non-finite or non-positive, or is no greater than ``1e-14``
            with the normalized-polynomial basis; ``rate`` or ``div_yield``
            is non-finite; ``vol`` is negative or non-finite; ``expiry`` is
            non-finite or not strictly positive;
            the time-step or independent path count is outside the documented
            range; retained spots exceed ``64_000_000`` values including time
            zero and both rows of each antithetic pair; or ``currency`` is unknown.
        TypeError
            If a non-``None`` ``currency`` is neither a string nor a ``Currency`` instance.

        """
        ...

    def price_american_unbiased(
        self,
        market: OptionMarketParams | dict[str, Any],
        pricing_seed: int,
        num_steps: int | None = None,
        currency: Currency | str | None = None,
        basis: str | None = None,
        basis_degree: int | None = None,
    ) -> LsmcResult:
        """
        Two-pass unbiased American option price.

        Mitigates the in-sample upward bias of single-pass LSMC by fitting
        the regression on a training path set seeded by the pricer's ``seed``
        and pricing on an independent path set seeded by ``pricing_seed``.

        Parameters
        ----------
        market : dict
            Serde form of the Rust ``OptionMarketParams``, as a dict. Every
            key is required: ``spot`` (spot level at time 0) and
            ``strike`` (same units); ``rate`` (continuously compounded
            risk-free rate, decimal); ``dividend_yield`` (continuous dividend
            yield, decimal); ``volatility`` (annualized GBM volatility,
            decimal); ``time_to_expiry`` (years); ``option_type`` (``"call"``
            or ``"put"``).
        pricing_seed : int
            Seed for the pricing pass; must differ from the pricer's training
            seed (passing the same value reintroduces the in-sample bias and
            is rejected).
        num_steps : int, optional
            Per-call exercise-grid override in ``[1, 100_000]``; defaults to
            the instance ``num_steps``. Subject to the retained-storage limit
            described by :class:`LsmcPricer`.
        currency : Currency | str | None, optional
            Currency instance or ISO currency code. Defaults to USD.
        basis : str, optional
            Per-call override of the regression basis family; defaults to
            the instance ``basis``.
        basis_degree : int, optional
            Per-call override of the basis degree; defaults to the instance
            ``basis_degree``.

        Returns
        -------
        LsmcResult
            Out-of-sample price and diagnostics from the frozen training policy.

        Raises
        ------
        ValueError
            If ``market`` has an unknown or missing key or a wrongly typed value, or ``pricing_seed`` equals the pricer's training seed; the time-step
            or independent path count is outside the documented range; or each
            pass exceeds ``64_000_000`` retained spot values including time zero
            and both rows of each antithetic pair. The input validation errors
            documented by :meth:`price_american` also apply.
        """
        ...
