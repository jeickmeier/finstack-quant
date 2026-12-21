"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/monte_carlo/engine.rs``."""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any, Literal
from finstack_quant.core.table import ArrowTable

from .._closed_form import HestonParams, OptionContractParams
from finstack_quant.models.monte_carlo._results import MoneyEstimate, MonteCarloResult, PathSummary
from finstack_quant._wire.models import HestonMcSettings, PathSimulationSpec

def simulate_paths(spec: PathSimulationSpec) -> PathSummary:
    """
    Simulate paths of any built-in process on a shared time grid.

    Binds Rust ``monte_carlo::simulate::simulate_paths``. The spec is plain
    data validated in Rust: it selects the process, the discretization scheme,
    the time grid and the random streams. The same spec always reproduces the
    same paths bit for bit, on any thread count.

    Parameters
    ----------
    spec : PathSimulationSpec
        ``PathSimulationSpec`` as a dict, with keys:

        - ``process`` : dict tagged by ``"type"`` plus that process's
          parameters. Rates, yields and volatilities are annualized decimals
          (``0.05`` for 5%); times are in years.

          - ``"gbm"`` : ``r``, ``q``, ``sigma``. State ``[spot]``.
          - ``"gbm_with_dividends"`` : ``params`` (GBM parameters) and
            ``dividends``, a list of ``[time, {"cash": amount}]`` or
            ``[time, {"proportional": fraction}]``. State ``[spot]``.
          - ``"multi_gbm"`` : ``assets`` (list of GBM parameters) and optional
            ``correlation`` (row-major ``n x n``). State ``[spot_0, ...]``.
          - ``"brownian"`` : ``mu``, ``sigma``. State ``[x]``.
          - ``"multi_brownian"`` : ``mus``, ``sigmas``, optional
            ``correlation``. State ``[x_0, ...]``.
          - ``"multi_ou"`` : ``kappas``, ``thetas``, ``sigmas``, optional
            ``correlation``. State ``[x_0, ...]``.
          - ``"hull_white_1f"`` : ``kappa``, ``volatility``
            (``{"times": [...], "values": [...]}``), ``theta_curve``,
            ``theta_times``. State ``[short_rate]``.
          - ``"cir"`` : ``kappa``, ``theta``, ``sigma``. State ``[short_rate]``.
          - ``"cir_plus_plus"`` : ``params`` (CIR parameters),
            ``shift_curve``, ``shift_times``. State ``[short_rate]``.
          - ``"heston"`` : ``r``, ``q``, ``kappa``, ``theta``, ``vol_of_vol``,
            ``rho``, ``v0``. Supply ``[spot]``; the process derives variance from
            ``v0`` and returns ``[spot, variance]``.
          - ``"schwartz_smith"`` : ``kappa``, ``sigma_x``, ``mu_y``,
            ``sigma_y``, ``rho_xy``, optional ``lambda_x``. State ``[x, y]``.
          - ``"local_vol"`` : ``r``, ``q`` and ``surface``, a Dupire local
            volatility grid ``{"expiries": [...], "strikes": [...],
            "kind": "explicit",
            "local_vols": [...]}`` (row-major, expiry as the slow axis) such
            as ``json.loads(LocalVolSurface.to_json())`` from
            :mod:`finstack_quant.models.volatility`. State ``[spot]``. Use a
            fine time grid: the scheme freezes the volatility over each step.
          - ``"lmm"`` : ``num_forwards``, ``num_factors`` (2 or 3),
            ``tenors`` (``num_forwards + 1`` year fractions),
            ``accrual_factors``, ``displacements``, ``vol_times``,
            ``vol_values`` (per volatility period, per forward, three factor
            loadings) and ``initial_forwards``. State ``[forward_0, ...]``,
            simple forward rates under the terminal measure;
            ``initial_state`` must equal ``initial_forwards``, and the time
            grid must contain every fixing date and volatility breakpoint
            inside the horizon.
          - ``"rough_bergomi"`` : ``r``, ``q``, ``hurst`` (``{"h": H}`` with
            ``H`` in ``(0, 1)``), ``eta``, ``rho`` and ``xi``, the forward
            variance curve ``{"interpolation": "linear" |
            "constant_intervals", "times": [...], "values": [...]}``. State
            ``[spot]``.
          - ``"rough_heston"`` : ``r``, ``q``, ``hurst`` (``H`` in
            ``(0, 0.5)``), ``kappa``, ``theta``, ``vol_of_vol``, ``rho``, ``v0``.
            Supply ``[spot]``; the process derives variance from ``v0`` and
            returns ``[spot, variance]``. At most 8,000 steps.
          - ``"cheyette_rough"`` : ``kappa``, ``sigma_base`` (base volatility
            schedule in decimal rate units per square-root year, e.g.
            ``{"interpolation": "linear", "amplitudes": [[0.0, 0.005]]}``
            for a flat 50 bp amplitude; ``"constant_intervals"`` uses ending
            times), ``hurst``, ``eta``, ``rho``,
            ``phi_times`` and ``phi_values`` (initial forward curve). State
            ``[x, y]``, normally started at ``[0, 0]``; the short rate is
            ``x`` plus the initial forward rate.

        - ``scheme`` : ``"default"`` (the process's canonical scheme — its
          exact transition where one exists, quadratic-exponential for
          square-root variance, Euler otherwise; used when omitted),
          ``"euler"``, ``"log_euler"`` or ``"milstein"``. ``"log_euler"`` and
          ``"milstein"`` apply to ``"gbm"`` and ``"multi_gbm"`` only, except
          that ``"local_vol"`` also accepts ``"log_euler"`` (its default);
          ``"lmm"``, ``"rough_bergomi"``, ``"rough_heston"`` and
          ``"cheyette_rough"`` accept ``"default"`` only.
        - ``initial_state`` : list of float, the state at time zero in the
          process's authored state layout. Heston and rough Heston take the
          opening spot only and derive variance from the process's ``v0``.
        - ``time_grid`` : ``{"type": "uniform", "expiry": years, "num_steps": n}``
          or ``{"type": "times", "times": [0.0, ...]}`` with strictly
          increasing year fractions.
        - ``num_paths`` : int in ``[1, 100_000]``, the number of independent
          random streams.
        - ``seed`` : str, root seed of the Philox generator as a decimal
          string of an unsigned 64-bit integer, for example ``"7"``.
        - ``antithetic`` : bool, default ``False``. When ``True`` each stream's
          path is followed by its antithetic partner, driven by the negated
          normal draws.
        - ``fbm`` : dict, optional. Generator of the fractional noise that
          ``"rough_bergomi"`` and ``"cheyette_rough"`` consume:
          ``{"type": "volterra"}`` (used when omitted; the Riemann-Liouville
          Volterra process of the published models, uniform grids only),
          ``{"type": "cholesky"}`` (exact fractional Brownian motion, at most
          8,000 steps) or ``{"type": "windowed_conditional",
          "near_field_size": n}`` (approximate fractional Brownian motion
          with an ``n``-step window; ``n`` optional). The last two give a
          different model with the same forwards.

    Returns
    -------
    PathSummary
        Every simulated state, including the initial state at time zero, in
        stream order.

    Raises
    ------
    ValueError
        If ``spec`` is not valid ``PathSimulationSpec`` data (unknown key or
        tag, missing field, wrong type); a process parameter or correlation
        matrix is out of range; the scheme is not available for the process;
        ``fbm`` is set for a process that does not consume fractional noise;
        ``initial_state`` has the wrong length or lies outside the process's
        domain (for example a non-positive GBM spot); the time grid is
        invalid; ``num_paths`` is outside ``[1, 100_000]``; the output would
        exceed ``64_000_000`` stored values; or a simulated state is
        non-finite.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import simulate_paths
    >>> spec = {
    ...     "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": 0.2},
    ...     "initial_state": [100.0],
    ...     "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 2},
    ...     "num_paths": 3,
    ...     "seed": "7",
    ... }
    >>> paths = simulate_paths(spec)
    >>> (paths.num_paths, paths.times, paths.factor_names)
    (3, [0.0, 0.5, 1.0], ['spot'])
    >>> heston = simulate_paths({
    ...     **spec,
    ...     "process": {
    ...         "type": "heston",
    ...         "r": 0.04,
    ...         "q": 0.01,
    ...         "kappa": 2.0,
    ...         "theta": 0.05,
    ...         "vol_of_vol": 0.3,
    ...         "rho": -0.7,
    ...         "v0": 0.03,
    ...     },
    ...     "initial_state": [100.0],
    ...     "antithetic": True,
    ... })
    >>> (heston.num_simulated_paths, heston.factor_names)
    (6, ['spot', 'variance'])
    """
    ...

def estimate_panel(estimates: Sequence[MoneyEstimate], reference: float | None = None) -> ArrowTable:
    """
    Summarize repeated runs of one Monte Carlo price, grouped by path count.

    Answers "does four times the paths halve the error?": for each path count
    it compares the error the pricer reports (``mean_stderr``) with the actual
    spread of the separate runs' estimates (``estimate_std_dev``) and, against
    a reference price, their root-mean-square error. Runs at one path count
    should differ only in their seed.

    Parameters
    ----------
    estimates : Sequence[MoneyEstimate]
        Estimates of the same price from separate runs (a result's
        ``estimate``), all in one currency. Groups follow the first
        appearance of each ``num_paths``.
    reference : float or None
        Exact price in the estimates' currency units, such as a closed-form
        value. ``None`` leaves the error columns null.

    Returns
    -------
    ArrowTable
        One row per path count with columns ``num_paths``, ``runs``,
        ``mean_estimate``, ``mean_stderr`` (null when a run lacks a standard
        error), ``estimate_std_dev`` (sample deviation across runs, null for
        one run), ``mean_error`` and ``rms_error`` (estimate less
        ``reference``).

    Raises
    ------
    ValueError
        If ``estimates`` is empty, mixes currencies, or ``reference`` is not
        finite.
    TypeError
        If an estimate is not a :class:`MoneyEstimate`.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer, estimate_panel
    >>> market = dict(
    ...     spot=100, strike=100, rate=0.04, dividend_yield=0.0, volatility=0.25, time_to_expiry=1.0, option_type="call"
    ... )
    >>> grid = {"type": "times", "times": [0.0, 1.0]}
    >>> runs = [EuropeanPricer(n, seed).price_gbm(market, grid).estimate for n in (256, 1024) for seed in range(4)]
    >>> panel = estimate_panel(runs).to_pandas()
    >>> panel["num_paths"].tolist(), panel["runs"].tolist()
    ([256, 1024], [4, 4])
    """
    ...

def price_heston(
    contract: OptionContractParams | dict[str, Any],
    heston: HestonParams | dict[str, Any],
    settings: HestonMcSettings,
) -> MonteCarloResult:
    """Price a European Heston option using quadratic-exponential Monte Carlo.

    Parameters
    ----------
    contract : OptionContractParams or dict
        Spot and strike in quote currency, positive expiry in years, annual
        continuous rates and a call or put payoff.
    heston : HestonParams or dict
        Validated opening variance and stochastic variance dynamics or their
        canonical structured form.
    settings : HestonMcSettings
        Required ``time_grid`` from zero to expiry in years. Supply a uniform
        grid with positive ``num_steps`` or explicit increasing ``times``.
        Optional independent estimator count ``num_paths`` from 2 to 10,000,000,
        decimal string Philox ``seed`` and ISO ``currency`` use registry defaults.
        Optional ``capture`` selects physical paths, for example ``{"mode": "all"}``.

    Returns
    -------
    MonteCarloResult
        Discounted estimate, uncertainty, run metadata and optional path observations.

    Raises
    ------
    ValueError
        If a structured input, model parameter, simulation setting, or computed payoff is invalid.

    Sources
    -------
    - docs/REFERENCES.md#andersen-2008-heston-qe

    Examples
    --------
    >>> from finstack_quant.models import HestonParams, OptionContractParams
    >>> from finstack_quant.models.monte_carlo import price_heston
    >>> contract = OptionContractParams(
    ...     spot=100, strike=100, rate=0.05, dividend_yield=0, time_to_expiry=1, option_type="put"
    ... )
    >>> heston = HestonParams(v0=0.04, kappa=2.0, theta=0.04, vol_of_vol=0.3, rho=-0.7)
    >>> grid = {"type": "uniform", "expiry": 1.0, "num_steps": 52}
    >>> result = price_heston(contract, heston, {"time_grid": grid, "num_paths": 5000})
    >>> result.estimate.num_paths
    5000
    >>> # QuantLib analytic put. Allow six sampling standard errors for 5,000 paths.
    >>> assert abs(result.estimate.mean.amount - 5.517161015221558) < 0.95
    """
    ...

def strong_error_table(
    spec: PathSimulationSpec,
    schemes: Sequence[Literal["default", "euler", "log_euler", "milstein"]],
    steps: Sequence[int],
    factor: int,
) -> ArrowTable:
    """Strong error of several schemes at several step counts against the exact step.

    For each step count the spec is simulated once on its process's default
    scheme (exact where one exists) and once per listed scheme, all on the
    same seed, path count and uniform grid, and each scheme's
    :meth:`PathSummary.strong_error` against the default run is reported.

    Parameters
    ----------
    spec : PathSimulationSpec
        Simulation to vary, as for :func:`simulate_paths`. Its ``time_grid``
        must be ``"uniform"``, whose ``expiry`` is kept; its ``scheme`` is
        ignored.
    schemes : Sequence[str]
        Schemes to measure, one output column each, in order.
    steps : Sequence[int]
        Positive step counts over the horizon, one row each, in order.
    factor : int
        Zero-based state column whose horizon value is compared (``0`` is spot
        for GBM).

    Returns
    -------
    ArrowTable
        Column ``num_steps`` and one column per scheme, named by its label,
        holding the root-mean-square horizon gap in the factor's units.

    Raises
    ------
    ValueError
        If the grid is not uniform, the process does not support a scheme, a
        step count is zero, the factor is out of range, or a simulation fails.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import strong_error_table
    >>> spec = {
    ...     "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": 0.2},
    ...     "initial_state": [100.0],
    ...     "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 4},
    ...     "num_paths": 64,
    ...     "seed": "7",
    ... }
    >>> table = strong_error_table(spec, ["euler", "default"], [4, 16], 0).to_pandas()
    >>> list(table.columns), table["default"].tolist()
    (['num_steps', 'euler', 'default'], [0.0, 0.0])
    """
    ...
