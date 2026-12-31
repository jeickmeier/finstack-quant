"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/monte_carlo/engine.rs``."""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any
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
            ``[time, {"proportional": fraction}]`` in strictly increasing
            positive ex times. Cash is the requested ex-value per share in
            spot units and the fraction lies in [0, 1]. Uniform grids add
            ex times. Explicit grids must already include them. Each node
            gives post-ex ``[spot]``, with zero absorbing after depletion.
          - ``"multi_gbm"`` : ``assets`` (list of GBM parameters) and optional
            ``correlation`` (row-major ``n x n``). State ``[spot_0, ...]``.
          - ``"brownian"`` : ``mu``, ``sigma``. State ``[x]``.
          - ``"multi_brownian"`` : ``mus``, ``sigmas``, optional
            ``correlation``. State ``[x_0, ...]``.
          - ``"multi_ou"`` : ``kappas``, ``thetas``, ``sigmas``, optional
            ``correlation``. State ``[x_0, ...]``. For all three multi-factor
            processes supply ``pivot_tolerance`` in [0, 1) only when providing
            a correlation matrix.
          - ``"hull_white_1f"`` : ``kappa``, ``volatility``
            (``{"times": [...], "values": [...]}``), ``theta_curve``,
            ``theta_times``. State ``[short_rate]``.
          - ``"cir"`` : ``kappa``, ``theta``, ``sigma``. State ``[short_rate]``.
          - ``"cir_plus_plus"`` : ``params`` (CIR parameters),
            ``shift_curve``, ``shift_times``. Supply the nonnegative unshifted
            opening factor. Shifts start at zero, apply at the knot and remain
            flat beyond the last knot. Output includes the signed shift at every node.
          - ``"heston"`` : ``r``, ``q``, ``kappa``, ``theta``, ``vol_of_vol``,
            ``rho``, ``v0``. Supply ``[spot]``; the process derives variance from
            ``v0`` and returns ``[spot, variance]``.
          - ``"schwartz_smith"`` : ``kappa``, ``sigma_x``, ``mu_y``,
            ``sigma_y``, ``rho_xy``, ``lambda_x``. The short log drift
            subtracts the explicit ``lambda_x``. Both volatilities and the
            mean-reversion speed can be zero. State ``[x, y]``.
          - ``"local_vol"`` : ``r``, ``q``, ``boundary`` and ``surface``, a Dupire local
            volatility grid ``{"expiries": [...], "strikes": [...],
            "kind": "explicit",
            "local_vols": [...]}`` (row-major, expiry as the slow axis) such
            as ``json.loads(LocalVolSurface.to_json())`` from
            :mod:`finstack_quant.models.volatility`. Boundary ``"strict"``
            rejects outside-grid coordinates and requires origin support.
            ``"flat"`` holds boundary values constant. State ``[spot]``. Use a
            fine time grid: the scheme freezes the volatility over each step.
          - ``"lmm"`` : ``num_factors`` (2 or 3),
            ``tenors`` (one more year fraction than forward rates),
            ``accrual_factors``, ``displacements``, ``vol_times``,
            ``vol_values`` (per volatility period, per forward, exactly
            ``num_factors`` loadings) and ``initial_forwards``. State ``[forward_0, ...]``,
            simple forward rates under the terminal measure;
            ``initial_state`` must be empty, and the time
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

        - ``scheme`` selects the process transition. GBM, Brownian, multi-OU and
          Hull–White take ``"exact"``, CIR and CIR++ ``"qe"``, Heston ``"qe_m"``,
          local volatility ``"log_euler"``, Schwartz–Smith ``"exact_schwartz_smith"``
          and LMM ``"lmm_predictor_corrector"``. The rough model labels are
          ``"rough_bergomi_euler"``, ``"rough_heston_hybrid"`` and
          ``"cheyette_rough_frozen_amplitude"``.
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
        - ``antithetic`` : bool. When ``True`` each stream's
          path is followed by its antithetic partner, driven by the negated
          normal draws.
        - ``use_parallel`` selects native worker threads when true.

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
        ``initial_state`` has the wrong length or lies outside the process's
        domain (for example a non-positive GBM spot); the time grid is
        invalid; ``num_paths`` is outside ``[1, 100_000]``; the output would
        exceed ``64_000_000`` stored values; or a simulated state is
        non-finite.
    RuntimeError
        If a numerical transition or shifted rate cannot be represented.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import simulate_paths
    >>> spec = {
    ...     "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": 0.2},
    ...     "scheme": "exact",
    ...     "use_parallel": False,
    ...     "antithetic": False,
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
    ...     "scheme": "qe_m",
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
    >>> runs = [
    ...     EuropeanPricer(n, seed, False, False).price_gbm(market, grid, currency="USD").estimate
    ...     for n in (256, 1024)
    ...     for seed in range(4)
    ... ]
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
        Specify ``num_paths`` from 2 to 10,000,000 independent estimators, decimal
        string Philox ``seed``, ISO ``currency``, ``antithetic`` pairing and native
        worker execution via ``use_parallel``. Each antithetic pair counts once.
        Optional ``capture`` selects physical paths, for example ``{"mode": "all"}``.

    Returns
    -------
    MonteCarloResult
        Discounted estimate, uncertainty, run metadata and optional path observations.

    Raises
    ------
    ValueError
        If a structured input, parameter, setting or simulated payoff is invalid,
        including a divergent QE-M conditional stock moment.
    RuntimeError
        If a finite transition or variance integral cannot be represented.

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
    >>> settings = {
    ...     "time_grid": grid,
    ...     "num_paths": 5000,
    ...     "seed": "42",
    ...     "currency": "USD",
    ...     "antithetic": False,
    ...     "use_parallel": False,
    ... }
    >>> result = price_heston(contract, heston, settings)
    >>> result.estimate.num_paths
    5000
    >>> # QuantLib analytic put. Allow six sampling standard errors for 5,000 paths.
    >>> assert abs(result.estimate.mean.amount - 5.517161015221558) < 0.95
    """
    ...
