"""Freeze a release vintage before fitting or evaluating a forecast.

>>> from finstack_quant import econ
>>> releases = [
...     {"id": "v1", "entity": "A", "name": "sales", "period": 1, "period_end": 90, "available": 95, "value": 8.0},
...     {"id": "v2", "entity": "A", "name": "sales", "period": 1, "period_end": 90, "available": 98, "value": 9.0},
... ]
>>> vintage = econ.releases_as_of({"entity": "A", "names": ["sales"], "last": 1, "cutoff": 97, "releases": releases})
>>> vintage[0]["ids"]
['v1']
"""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any

import numpy as np
import numpy.typing as npt
import pandas as pd
import polars as pl
from finstack_quant.core.table import ArrowTable
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.reporting.accessors import ArdlSimulationPlots

from finstack_quant.econ._results import ForecastEvaluation, ForecastExplanation
from finstack_quant._wire.econ import (
    ArdlFit,
    ArdlPrediction,
    ArdlPredictionSpec,
    ArdlSimulationSpec,
    ArdlSpec,
    CombinationResult,
    CombinationSpec,
    ConditionalVarFit,
    ConditionalVarSpec,
    DriverSpliceSpec,
    EventEvaluation,
    EventEvaluationSpec,
    ExplanationSpec,
    ForecastEvaluationSpec,
    NowcastFit,
    NowcastSpec,
    ReleaseRow,
    ReleasesAsOfSpec,
    Sample,
    SampleSpec,
)
from finstack_quant.core.math.stats import MatrixInput

def sample(spec: SampleSpec) -> Sample:
    """Select the latest available panel records and compute exact-period changes.

    Parameters
    ----------
    spec : SampleSpec
        Give each distinct column name a unit and supply a nonempty fixed list of unique peer IDs.
        Each release needs a unique ID and one finite value or None per column. For each entity and
        period, hold period_end fixed and increase revision with publication day. Use signed days
        since 1970-01-01 for period_end, available, the inclusive period-end limit data_cutoff and
        inclusive publication cutoff as_of. Lag and lead distances are positive counts of integer
        periods. Leads use information through as_of, which may postdate the row. Freeze a separate
        vintage at each historical decision.

    Returns
    -------
    Sample
        Latest eligible whole rows in entity then period order. ``source_rows`` gives their
        zero-based input indices. ``positions`` maps input rows back to selected positions or None,
        and ``exclusions`` lists omitted releases in input order by source_row, id and reason.
        Masks, shifts, differences and reasons follow selected row and column order. Differences use
        current minus lagged values in input units. Absent periods leave None cells.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Names, units, peer IDs, keys, dates, revisions, dimensions, values or distances
        are invalid, or the request exceeds the workspace limit.
    RuntimeError
        A change cannot be represented in finite precision.

    Sources
    -------
    - Croushore and Stark (2001). A real-time data set for macroeconomists.
      https://doi.org/10.1016/S0304-4076(01)00072-0

    docs/REFERENCES.md#econ-evaluation

    Examples
    --------
    >>> from finstack_quant import econ
    >>> rows = [
    ...     {
    ...         "id": "r2",
    ...         "entity": "A",
    ...         "period": 2,
    ...         "period_end": 30,
    ...         "available": 32,
    ...         "revision": 1,
    ...         "values": [12.0],
    ...     },
    ...     {
    ...         "id": "r1",
    ...         "entity": "A",
    ...         "period": 1,
    ...         "period_end": 15,
    ...         "available": 16,
    ...         "revision": 1,
    ...         "values": [10.0],
    ...     },
    ... ]
    >>> panel = econ.sample({
    ...     "names": ["sales"],
    ...     "units": ["USD"],
    ...     "peers": ["A"],
    ...     "data_cutoff": 30,
    ...     "as_of": 32,
    ...     "lag": 1,
    ...     "lead": 1,
    ...     "rows": rows,
    ... })
    >>> panel["source_rows"], panel["differences"]
    ([1, 0], [[None], [2.0]])
    >>> early = econ.sample({
    ...     "names": ["sales"],
    ...     "units": ["USD"],
    ...     "peers": ["A"],
    ...     "data_cutoff": 30,
    ...     "as_of": 31,
    ...     "lag": 1,
    ...     "lead": 1,
    ...     "rows": rows,
    ... })
    >>> early["exclusions"]
    [{'source_row': 0, 'id': 'r2', 'reason': 'not_released'}]
    """
    ...

def ardl(
    x: MatrixInput,
    y: Sequence[float | None] | npt.NDArray[Any] | pd.Series | pl.Series,
    periods: Sequence[int] | npt.NDArray[Any] | pd.Series | pl.Series,
    spec: ArdlSpec,
) -> ArdlFit:
    """Select and fit a stationary quarterly ARDL equation by BIC on one common sample.

    Parameters
    ----------
    x : MatrixInput
        Finite matrix with one row per quarter, even for missing outcomes, and one column
        per driver in ``spec["names"]`` order. Keep units fixed and omit intercept and lags.
    y : Sequence[float | None] | npt.NDArray[Any] | pd.Series | pl.Series
        One finite outcome in target units per row of ``x``. Use None for missing outcomes,
        excluding the row and any common-sample row that needs it as a lag.
    periods : Sequence[int] | npt.NDArray[Any] | pd.Series | pl.Series
        Distinct signed 32-bit fiscal quarter ordinals aligned with ``x`` and ``y``. Rows may
        arrive out of order. Calendar gaps never shorten lags.
        Periods divisible by four represent fiscal Q1 when ``seasonal`` is enabled.
    spec : ArdlSpec
        Supply at least one distinct driver name and a nonempty list of distinct orders.
        Each order sets ``p`` previous outcomes and driver lags zero through ``q``, both
        nonnegative. The maximum lags determine the common sample. Optional ``start`` bounds
        both target and lag quarters inclusively. Set ``seasonal`` (default False) for Q2–Q4
        indicators. The first stable candidate with the lowest BIC wins.

    Returns
    -------
    ArdlFit
        Selected stable order, terms, regression coefficients, design rank, dated
        residuals ``(period, residual)``, excluded quarters, autoregressive spectral
        radius, and common-sample candidate BIC scores.

    Raises
    ------
    TypeError
        An argument has an incompatible container, non-numeric outcome or non-integer period.
    ValueError
        Input masks, dimensions, dates, values or orders are invalid, a design lacks full rank
        or positive residual variance, or no candidate has stationary outcome dynamics.
    OverflowError
        A quarter ordinal falls outside the signed 32-bit range.
    RuntimeError
        The regression solve or covariance computation fails.

    Sources
    -------
    - Schwarz (1978). Estimating the Dimension of a Model.
      https://doi.org/10.1214/aos/1176344136

    docs/REFERENCES.md#econ-forecast

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [[1.0], [4.0], [0.0], [3.0], [6.0], [2.0], [5.0], [1.0], [4.0], [0.0], [3.0], [6.0]]
    >>> y = [1.5, 3.4, 1.8, 3.7, 5.6, 2.0, 3.9, 2.3, 4.2, 2.6, 2.5, 4.4]
    >>> fit = econ.ardl(x, y, list(range(12)), {"names": ["orders"], "orders": [{"p": 1, "q": 0}]})
    >>> fit["order"], len(fit["residuals"]) > 0
    ({'p': 1, 'q': 0}, True)
    """
    ...

def predict_ardl(fit: ArdlFit, spec: ArdlPredictionSpec) -> ArdlPrediction:
    """Project deterministic conditional mean forecasts forward from a fitted ARDL equation.

    Parameters
    ----------
    fit : ArdlFit
        Frozen result from :func:`ardl`. Preserve the selected lag orders, coefficients
        and original driver order. Prediction holds them fixed.
    spec : ArdlPredictionSpec
        Supply unique fiscal quarters as (period, value) outcome history in target units and
        (period, values) driver rows in fitted column order and original units. Anchor the recursion
        at the latest outcome. Include required outcome lags and all drivers from the earliest
        needed lag through inclusive ``end``, strictly after the anchor.

    Returns
    -------
    ArdlPrediction
        Quarter ordinals and conditional means in target units from the next quarter through
        ``end``. Forecasts supply future outcome lags while driver rows stay fixed.

    Raises
    ------
    TypeError
        ``fit`` or ``spec`` is not a dictionary or contains an unserializable field.
    ValueError
        History or drivers are incomplete, nonfinite, duplicated, or ``end`` does not follow
        the last released outcome.
    RuntimeError
        The dynamic recursion overflows finite precision.

    Sources
    -------
    - Hyndman and Athanasopoulos (2021), *Forecasting: Principles and Practice*, 3rd ed.
      Forecasting with regression.
      https://otexts.com/fpptr/forecasting-regression.html

    docs/REFERENCES.md#econ-forecast

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [[1.0], [4.0], [0.0], [3.0], [6.0], [2.0], [5.0], [1.0], [4.0], [0.0], [3.0], [6.0]]
    >>> y = [1.5, 3.4, 1.8, 3.7, 5.6, 2.0, 3.9, 2.3, 4.2, 2.6, 2.5, 4.4]
    >>> fit = econ.ardl(x, y, list(range(12)), {"names": ["orders"], "orders": [{"p": 1, "q": 0}]})
    >>> pred = econ.predict_ardl(fit, {"history": [(11, 5.0)], "drivers": [(11, [3.0]), (12, [4.0])], "end": 12})
    >>> pred["periods"], len(pred["mean"])
    ([12], 1)
    """
    ...

def nowcast(spec: NowcastSpec) -> NowcastFit:
    """Estimate pending quarterly targets from monthly bridges or joint dynamic factors.

    Parameters
    ----------
    spec : NowcastSpec
        Supply the target entity, ordered target names, quarterly releases and monthly vintages.
        Request the last fiscal quarter alone or with its predecessor. Set first to last or last
        minus one. Set period_end to the close of last and cutoff to the inclusive information date,
        both in days since 1970-01-01. An earlier previous_cutoff enables revision attribution. Set
        window in quarters or omit for expanding history. Require min_history of at least four and
        min_errors of at least two aligned historical errors. For bridges give distinct target and
        indicator rules with at least min_history matched outcomes per fitted equation. For joint
        estimation supply factor with an empty rules list, all quarterly targets, more monthly
        indicators than factors, a positive EM iteration budget and tolerance in (0, 1). Each series
        needs at least factors + 2 distinct visible observations per vintage and each quarterly
        driver needs min_history observations before last.

    Returns
    -------
    NowcastFit
        Means ordered by quarter then target, optional row-major joint sample covariance, optional
        fitted dynamic factor state ``factor``, per-row equation diagnostics and update
        breakdowns, historical refit ``attempts`` with first-release IDs and statuses, matured
        error count, included and excluded error periods, and any unavailability reason. An
        unsupported bridge can leave a mean absent. Historical factor failures appear in attempts. A
        numerical or convergence failure there withholds the joint covariance.

    Raises
    ------
    TypeError
        ``spec`` is not a dictionary or contains an unserializable value.
    ValueError
        Labels, cutoffs, dates, rules, aggregation weights, or sample thresholds are invalid or
        exceed workspace bounds, or the current factor vintage lacks sufficient released history.
    RuntimeError
        The current factor fit exhausts its iteration budget or required moments overflow.

    Sources
    -------
    - Angelini et al. (2008). Short-term forecasts of euro area GDP growth.
      https://www.ecb.europa.eu/pub/pdf/scpwps/ecbwp949.pdf

    docs/REFERENCES.md#econ-forecast

    Examples
    --------
    >>> from finstack_quant import econ
    >>> releases = [
    ...     {
    ...         "id": f"q-{p}",
    ...         "entity": "macro",
    ...         "name": "output",
    ...         "period": p,
    ...         "period_end": end,
    ...         "available": published,
    ...         "value": output,
    ...     }
    ...     for p, (end, published, output) in enumerate([
    ...         (0, 10, 2.4),
    ...         (90, 100, 3.5),
    ...         (180, 190, 2.5),
    ...         (270, 280, 3.6),
    ...         (360, 370, 1.8),
    ...         (450, 460, 2.9),
    ...         (540, 550, 4.0),
    ...         (630, 640, 3.0),
    ...         (720, 730, 3.3),
    ...     ])
    ... ]
    >>> monthly = [
    ...     {
    ...         "id": f"ord-{p}-1",
    ...         "name": "orders",
    ...         "period": p,
    ...         "month": 1,
    ...         "available": published,
    ...         "value": orders,
    ...     }
    ...     for p, (published, orders) in enumerate([
    ...         (-40, 3),
    ...         (50, 6),
    ...         (140, 2),
    ...         (230, 5),
    ...         (320, 1),
    ...         (410, 4),
    ...         (500, 7),
    ...         (590, 3),
    ...         (680, 6),
    ...     ])
    ... ]
    >>> fit = econ.nowcast({
    ...     "entity": "macro",
    ...     "targets": ["output"],
    ...     "releases": releases,
    ...     "monthly": monthly,
    ...     "rules": [
    ...         {"target": "output", "indicator": "orders", "aggregation": "sum", "weights": None, "growth": False}
    ...     ],
    ...     "first": 8,
    ...     "last": 8,
    ...     "period_end": 720,
    ...     "cutoff": 710,
    ...     "min_history": 4,
    ...     "min_errors": 2,
    ... })
    >>> len(fit["means"]), fit["rows"][0]["period"], fit["rows"][0]["target"]
    (1, 8, 'output')
    """
    ...

def conditional_var(spec: ConditionalVarSpec) -> ConditionalVarFit:
    """Fit a quarterly VAR by BIC and condition baseline paths on driver scenarios.

    Parameters
    ----------
    spec : ConditionalVarSpec
        Give distinct names in driver order and consecutive released (period, values) rows through
        or before decision quarter ``current``. Supply ``initial`` only when history ends early, in
        which case it must cover every missing quarter through current. Stack means by quarter then
        driver and flatten the joint covariance by row. Set inclusive ``end >= current`` and
        positive BIC lag cap ``max_lags`` (default 1). Optional scenarios have unique names other
        than "base" and distinct driver and horizon pairs within each scenario. Horizon zero means
        current. Give a level or additive shift (``relative=True``) in driver units and guidance
        variance in squared units, zero for a hard restriction.

    Returns
    -------
    ConditionalVarFit
        The unrestricted "base" path and successfully conditioned paths, with warnings for
        individual conditioning failures. Each path starts at the first pending quarter or at
        current if already observed. Both covariance axes use quarter then driver order.
        Restrictions beyond end can affect earlier means without extending the reported path.

    Raises
    ------
    TypeError
        ``spec`` is not a dictionary or contains an unserializable value.
    ValueError
        History has gaps or nonfinite entries, prior moments are invalid or incompatible, no
        stationary VAR order exists, or scenario keys collide.
    RuntimeError
        Fitting or propagating the baseline path fails numerically.

    Sources
    -------
    - Waggoner and Zha (1998). Conditional forecasts in dynamic multivariate models.
      https://fraser.stlouisfed.org/title/working-papers-federal-reserve-bank-atlanta-8586/conditional-forecasts-dynamic-multivariate-models-656664/fulltext

    docs/REFERENCES.md#econ-forecast

    Examples
    --------
    >>> from finstack_quant import econ
    >>> fit = econ.conditional_var({
    ...     "names": ["orders"],
    ...     "history": [
    ...         (1, [0.04]),
    ...         (2, [0.0]),
    ...         (3, [0.03]),
    ...         (4, [0.06]),
    ...         (5, [0.02]),
    ...         (6, [0.05]),
    ...         (7, [0.01]),
    ...         (8, [0.04]),
    ...         (9, [0.0]),
    ...         (10, [0.03]),
    ...         (11, [0.06]),
    ...         (12, [0.02]),
    ...     ],
    ...     "current": 12,
    ...     "end": 13,
    ...     "max_lags": 1,
    ...     "scenarios": [
    ...         {
    ...             "name": "stress",
    ...             "restrictions": [
    ...                 {
    ...                     "driver": "orders",
    ...                     "horizon": 1,
    ...                     "unit": "decimal",
    ...                     "value": -0.01,
    ...                     "relative": True,
    ...                     "variance": 0.0,
    ...                 }
    ...             ],
    ...         }
    ...     ],
    ... })
    >>> [p["name"] for p in fit["paths"]]
    ['base', 'stress']
    """
    ...

def releases_as_of(spec: ReleasesAsOfSpec) -> list[ReleaseRow]:
    """Select the latest release of each series and quarter visible at a cutoff.

    A revision published on the cutoff day replaces earlier versions. Nothing is
    carried forward: a quarter with no visible release of any requested series has
    no row, and a series missing from a quarter is ``None`` in that row.

    Parameters
    ----------
    spec : ReleasesAsOfSpec
        ``releases``: unsorted dated releases of any entity and series. ``entity``:
        entity to select, matched exactly. ``names``: distinct series names in
        output column order. ``last``: inclusive last fiscal quarter ordinal.
        ``cutoff``: inclusive information cutoff in whole days since 1970-01-01.

    Returns
    -------
    list[ReleaseRow]
        One row per quarter in increasing order. ``values`` (in series units),
        ``ids`` (source IDs) and ``available`` (publication days) follow
        ``names``, with ``None`` where nothing was published by the cutoff.

    Raises
    ------
    TypeError
        ``spec`` is not a dictionary or contains an unserializable value.
    ValueError
        The entity is blank; a name is blank or repeated; or the archive holds a
        blank label, a repeated source ID, a nonfinite value, inconsistent quarter
        ends or two releases of one series and quarter on the same day. Also when
        the table of visible quarters by names exceeds the workspace limit.

    Sources
    -------
    - Croushore and Stark (2001). A real-time data set for macroeconomists.
      https://www.sciencedirect.com/science/article/pii/S0304407601000720

    docs/REFERENCES.md#econ-forecast

    Examples
    --------
    >>> from finstack_quant import econ
    >>> first = {
    ...     "id": "first",
    ...     "entity": "macro",
    ...     "name": "output",
    ...     "period": 8101,
    ...     "period_end": 20269,
    ...     "available": 20292,
    ...     "value": 0.010,
    ... }
    >>> revised = {**first, "id": "revised", "available": 20320, "value": 0.012}
    >>> request = {"releases": [revised, first], "entity": "macro", "names": ["output"], "last": 8101}
    >>> econ.releases_as_of({**request, "cutoff": 20319})[0]["values"]
    [0.01]
    >>> econ.releases_as_of({**request, "cutoff": 20320})[0]["ids"]
    ['revised']
    """
    ...

def splice_drivers(spec: DriverSpliceSpec) -> list[list[int | list[float]]]:
    """Append one macro path's mean driver rows to the released driver rows.

    The result is the ``drivers`` input of :func:`predict_ardl` for that scenario:
    the released rows unchanged, then one row per quarter from ``path["first"]``
    through ``end`` holding the path's means, reordered from ``path["names"]`` to
    ``names``.

    Parameters
    ----------
    spec : DriverSpliceSpec
        ``names``: output driver labels, for example a frozen ARDL fit's
        ``fit["spec"]["names"]``; each must appear in the path. ``drivers``:
        released ``(period, values)`` rows in ``names`` order, strictly increasing
        and strictly before ``path["first"]`` (default empty). ``path``: one
        base or scenario path from :func:`conditional_var`. ``end``: inclusive
        last fiscal quarter ordinal, inside the path.

    Returns
    -------
    list[list[int | list[float]]]
        Each two-element list holds the integer period followed by a list of driver
        values in ``names`` order. Released rows precede the path means from
        ``path["first"]`` through ``end``.

    Raises
    ------
    TypeError
        ``spec`` is not a dictionary or contains an unserializable value.
    ValueError
        A name is blank, repeated or missing from the path; a released row has the
        wrong width or a nonfinite value; released periods do not increase or
        reach ``path["first"]``; the path mean is not whole quarters; or ``end``
        lies outside the path.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> history = [(t, [((3 * t + 1) % 7) * 0.01]) for t in range(1, 13)]
    >>> fit = econ.conditional_var({"names": ["orders"], "history": history, "current": 12, "end": 13, "scenarios": []})
    >>> base = fit["paths"][0]
    >>> base["first"]  # the decision quarter, already observed
    12
    >>> rows = econ.splice_drivers({"names": ["orders"], "drivers": history[:11], "path": base, "end": 13})
    >>> rows[0]
    [1, [0.04]]
    >>> [period for period, _ in rows[-3:]]
    [11, 12, 13]
    """
    ...

def combine_forecasts(spec: CombinationSpec) -> CombinationResult:
    """Estimate forecast combination weights and aggregate point or empirical mixture forecasts.

    Parameters
    ----------
    spec : CombinationSpec
        In ``combination`` supply at least two distinct models, a positive window of complete
        decisions (default eight) and method "equal", "inverse_mse" or "granger_ramanathan". The
        last fits nonnegative unit-sum weights by least squares without an intercept. Use the same
        target, horizon, units and model order throughout. Optional history records contain a unique
        decision day since 1970-01-01, actual and forecasts. Use None for unavailable values. For a
        point estimate supply all current forecasts. For a mixture give a nonempty finite draw list
        per model and optional strictly increasing probabilities in (0, 1), default [0.1, 0.5, 0.9].

    Returns
    -------
    CombinationResult
        Model weights, MSEs in squared target units, retained and excluded decisions, optional point
        and mixture quantiles in target units and probability strictly below zero. Each model
        spreads its weight evenly across its own draws. Equal weights need no history. Other methods
        return empty weights and a reason without a complete window, leaving point and mixture
        absent.

    Raises
    ------
    TypeError
        ``spec`` is not a dictionary or contains an unserializable value.
    ValueError
        Model names, window, probabilities, history decisions, forecasts, or draws are invalid.
    RuntimeError
        MSE or mixture summary computation overflows finite precision.

    Sources
    -------
    - Granger and Ramanathan (1984). Improved methods of combining forecasts.
      https://doi.org/10.1002/for.3980030207

    docs/REFERENCES.md#econ-forecast

    Examples
    --------
    >>> from finstack_quant import econ
    >>> result = econ.combine_forecasts({
    ...     "combination": {"models": ["m1", "m2"], "method": "inverse_mse", "window": 2},
    ...     "history": [
    ...         {"decision": 10, "actual": 3.0, "forecasts": [4.0, 5.0]},
    ...         {"decision": 20, "actual": 3.0, "forecasts": [4.0, 5.0]},
    ...     ],
    ...     "current": [10.0, 6.0],
    ...     "draws": [[9.0, 11.0], [5.0, 7.0]],
    ...     "probabilities": [0.25, 0.5, 0.75],
    ... })
    >>> import numpy as np
    >>> np.testing.assert_allclose([result["fit"]["weights"][0], result["point"]], [0.8, 9.2], atol=1e-10, rtol=0)
    """
    ...

class ArdlSimulation(_FactoryOnly):
    """Quarterly predictive distributions from a simulated ARDL forecast.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> import json
    >>> result = json.loads(econ.schema.get("ardl_simulation.schema.json"))["examples"][0]
    >>> sim = econ.ArdlSimulation.from_json(json.dumps(result))
    >>> sim.to_arrow().column_names()
    ['period', 'p10', 'p50', 'p90', 'negative_frequency', 'replications', 'successful']
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this ArdlSimulation to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ArdlSimulation:
        """Read an ArdlSimulation from its native JSON representation.

        Parameters
        ----------
        json : str
            JSON text from ``to_json`` for this type. Preserve the original field names and units.

        Returns
        -------
        ArdlSimulation
            The stored result without rerunning the simulation.

        Raises
        ------
        TypeError
            If ``json`` is not a string.
        ValueError
            If the JSON is malformed or does not meet the ArdlSimulation contract.

        Examples
        --------
        >>> from finstack_quant.econ import ArdlSimulation
        >>> try:
        ...     ArdlSimulation.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def steps(self) -> list[ArdlSimulationStep]:
        """Read the forecast path.

        Returns
        -------
        list[ArdlSimulationStep]
            Quarterly quantiles and diagnostics in chronological order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def residual_dependence(self) -> ResidualDependence | None:
        """Inspect historical residual dependence.

        Returns
        -------
        ResidualDependence | None
            Correlation diagnostics, or None without macro innovations.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> ArdlSimulationPlots:
        """Draw the simulated median and P10 to P90 range.

        Returns
        -------
        ArdlSimulationPlots
            Call ``simulation.plot()`` for a fan chart in the target units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the forecast quantiles and draw counts by quarter.

        Returns
        -------
        ArrowTable
            Fiscal quarter ordinal, P10, P50, P90 in target units, negative
            frequency, replications and successful paths. A failed draw
            leaves the quantiles and negative frequency null.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the simulation as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row per simulated quarter.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the simulation as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per simulated quarter.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the simulation as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per simulated quarter.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class ArdlSimulationStep(_FactoryOnly):
    """Simulated quantiles and draw diagnostics for one fiscal quarter.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> import json
    >>> result = json.loads(econ.schema.get("ardl_simulation.schema.json"))["examples"][0]
    >>> step = econ.ArdlSimulationStep.from_json(json.dumps(result["steps"][0]))
    >>> step.period
    12
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this ArdlSimulationStep to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ArdlSimulationStep:
        """Read an ArdlSimulationStep from its native JSON representation.

        Parameters
        ----------
        json : str
            JSON text from ``to_json`` for this type. Preserve the original field names and units.

        Returns
        -------
        ArdlSimulationStep
            The stored result without rerunning the simulation.

        Raises
        ------
        TypeError
            If ``json`` is not a string.
        ValueError
            If the JSON is malformed or does not meet the ArdlSimulationStep contract.

        Examples
        --------
        >>> from finstack_quant.econ import ArdlSimulationStep
        >>> try:
        ...     ArdlSimulationStep.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def period(self) -> int:
        """Identify the forecast quarter.

        Returns
        -------
        int
            Fiscal quarter ordinal on the same clock as the input history.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def p10(self) -> float | None:
        """Read the simulated P10 level.

        Returns
        -------
        float | None
            P10 in the target units, or None when any replication failed.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def p50(self) -> float | None:
        """Read the simulated P50 level.

        Returns
        -------
        float | None
            P50 in the target units, or None when any replication failed.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def p90(self) -> float | None:
        """Read the simulated P90 level.

        Returns
        -------
        float | None
            P90 in the target units, or None when any replication failed.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def distribution(self) -> PredictiveDistribution:
        """Inspect the draws underlying this quarter.

        Returns
        -------
        PredictiveDistribution
            Draw counts, failure causes and optional retained target values.

        Notes
        -----
        This accessor does not raise.
        """
        ...

class PredictiveDistribution(_FactoryOnly):
    """Simulation counts, failures and optional draws for one predictive distribution.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> import json
    >>> result = json.loads(econ.schema.get("ardl_simulation.schema.json"))["examples"][0]
    >>> draws = econ.PredictiveDistribution.from_json(json.dumps(result["steps"][0]["distribution"]))
    >>> draws.replications
    8
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this PredictiveDistribution to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PredictiveDistribution:
        """Read a PredictiveDistribution from its native JSON representation.

        Parameters
        ----------
        json : str
            JSON text from ``to_json`` for this type. Preserve the original field names and units.

        Returns
        -------
        PredictiveDistribution
            The stored result without rerunning the simulation.

        Raises
        ------
        TypeError
            If ``json`` is not a string.
        ValueError
            If the JSON is malformed or does not meet the PredictiveDistribution contract.

        Examples
        --------
        >>> from finstack_quant.econ import PredictiveDistribution
        >>> try:
        ...     PredictiveDistribution.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def negative_frequency(self) -> float | None:
        """Read the frequency of negative outcomes.

        Returns
        -------
        float | None
            Fraction strictly below zero, or None if a draw failed.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def seed(self) -> int | None:
        """Read the random seed used for simulation.

        Returns
        -------
        int | None
            Joint simulation seed, or None for a weighted mixture.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def replications(self) -> int:
        """Count attempted simulations.

        Returns
        -------
        int
            Number of paths including any that failed.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def successful(self) -> int:
        """Count finite outcomes.

        Returns
        -------
        int
            Number of paths that produced a finite target value.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def blocks(self) -> int:
        """Count eligible residual blocks.

        Returns
        -------
        int
            Number of four-quarter blocks available before sampling.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def failures(self) -> dict[str, int]:
        """Inspect simulation failures by cause.

        Returns
        -------
        dict[str, int]
            Failed draw counts by reason, empty if every draw succeeded.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def draws(self) -> list[float] | None:
        """Read the retained target draws in sampling order.

        Returns
        -------
        list[float] | None
            Unsorted values in target units, or None if retention was disabled or any draw failed.

        Notes
        -----
        This accessor does not raise.
        """
        ...

class ResidualDependence(_FactoryOnly):
    """Historical correlation diagnostics for borrower and macro innovations.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> stats = econ.ResidualDependence.from_json('{"n_obs":12,"pairs":1,"max_absolute_correlation":0.3}')
    >>> stats.n_obs
    12
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this ResidualDependence to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ResidualDependence:
        """Read a ResidualDependence from its native JSON representation.

        Parameters
        ----------
        json : str
            JSON text from ``to_json`` for this type. Preserve the original field names and units.

        Returns
        -------
        ResidualDependence
            The stored result without rerunning the simulation.

        Raises
        ------
        TypeError
            If ``json`` is not a string.
        ValueError
            If the JSON is malformed or does not meet the ResidualDependence contract.

        Examples
        --------
        >>> from finstack_quant.econ import ResidualDependence
        >>> try:
        ...     ResidualDependence.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def n_obs(self) -> int:
        """Count paired training observations.

        Returns
        -------
        int
            Number of common quarters used for the correlations.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def pairs(self) -> int:
        """Count defined correlations.

        Returns
        -------
        int
            Number of borrower and macro pairs with a defined Pearson correlation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def max_absolute_correlation(self) -> float | None:
        """Read the strongest historical residual correlation by magnitude.

        Returns
        -------
        float | None
            Absolute correlation from zero to one, or None if no pair was defined.

        Notes
        -----
        This accessor does not raise.
        """
        ...

def simulate_ardl(spec: ArdlSimulationSpec) -> ArdlSimulation:
    """Simulate predictive ARDL distributions combining Gaussian macro draws and block shocks.

    Parameters
    ----------
    spec : ArdlSimulationSpec
        Supply a frozen :func:`ardl` fit with at least one contiguous four-quarter residual block.
        Gaps can separate valid blocks. Centering counts each supported date once. Pair quarter
        ordinals with outcome levels in ``history`` and with driver rows in fitted order before
        ``path.first`` in ``drivers``. The joint Gaussian path must include each fitted driver by
        name and cover inclusive ``end`` after the last observed outcome. Optional dated macro
        innovations affect only the dependence diagnostic. In ``simulation`` set an unsigned 32-bit
        seed, at least two replications and optional retain_draws (default False). Macro and
        residual draws use independent streams.

    Returns
    -------
    ArdlSimulation
        Chronological simulated P10, median and P90 in target units, negative outcome shares, draw
        diagnostics and optional historical dependence. A failed recursion counts against every step
        and suppresses quantiles, negative frequencies and retained draws across the path.

    Raises
    ------
    TypeError
        ``spec`` is not a dictionary or contains an unserializable value.
    ValueError
        The fit, history, macro path coverage, covariance, residual blocks, or simulation
        options are invalid.
    RuntimeError
        Path generation or covariance factorization fails numerically.

    Sources
    -------
    - Künsch (1989). The Jackknife and the Bootstrap for General Stationary Observations.
      https://doi.org/10.1214/aos/1176347265

    docs/REFERENCES.md#econ-forecast

    Examples
    --------
    >>> from finstack_quant import econ
    >>> x = [[1.0], [4.0], [0.0], [3.0], [6.0], [2.0], [5.0], [1.0], [4.0], [0.0], [3.0], [6.0]]
    >>> y = [1.5, 3.4, 1.8, 3.7, 5.6, 2.0, 3.9, 2.3, 4.2, 2.6, 2.5, 4.4]
    >>> fit = econ.ardl(x, y, list(range(12)), {"names": ["orders"], "orders": [{"p": 1, "q": 0}]})
    >>> path = econ.conditional_var({
    ...     "names": ["orders"],
    ...     "history": [(t, x[t]) for t in range(12)],
    ...     "current": 11,
    ...     "end": 12,
    ...     "max_lags": 1,
    ... })["paths"][0]
    >>> sim = econ.simulate_ardl({
    ...     "fit": fit,
    ...     "history": [(11, 5.0)],
    ...     "drivers": [],
    ...     "path": path,
    ...     "end": 12,
    ...     "simulation": {"seed": 42, "replications": 8, "retain_draws": False},
    ... })
    >>> sim.steps[0].period, sim.steps[0].distribution.replications
    (12, 8)
    """
    ...

def explain_forecast(spec: ExplanationSpec) -> ForecastExplanation:
    """Attribute a change in a blended forecast and reconcile the realized error.

    Parameters
    ----------
    spec : ExplanationSpec
        Identify the issuer, measure, reporting basis and units in the target label.
        Supply its fiscal period ordinal, original decision day and forecast components.
        Each blend needs distinct model names and nonnegative weights summing to one.
        All levels must be finite and in common target units.
        Supply an update, actual releases, or both. Each update can include intermediate
        forecasts after revisions, news and assumptions in that order. Omission leaves
        the previous level unchanged. New models have no intermediate levels. Optional
        realized values are forecasts from the original models with observed drivers.
        For a dynamic model, supply projection in place of an external rerun and paths
        in place of intermediate levels. Its initial path uses contiguous borrower
        history and drivers through the target in fitted column order. The realized
        driver rows start at the first unreported quarter. Supply each release as a
        value and publication day. Use signed days since 1970-01-01 in increasing
        order from decision to update to releases.

    Returns
    -------
    ForecastExplanation
        Original blend and per-model contributions in target units. When requested, ``"update"``
        reports the later forecast and sequential change decomposed into ``"revisions"``,
        ``"news"``, ``"assumptions"``, ``"refit"``, ``"reweight"`` and ``"membership"``,
        while ``"error"`` reports ``"first_error"``, optional ``"latest_error"`` (forecast minus
        actual), ``"driver_error"``, ``"residual_error"``, ``"unattributed"`` and release
        ``"revision"`` (first minus latest actual). Absent sections are ``None``.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The target, dates, model names, weights, component levels or releases are invalid.
    RuntimeError
        A contribution or total cannot be represented in finite precision.

    Sources
    -------
    - Hyndman and Athanasopoulos (2021), *Forecasting: Principles and Practice*, 3rd ed.
      Forecasting with regression.
      https://otexts.com/fpptr/forecasting-regression.html

    docs/REFERENCES.md#econ-explain-forecast

    Examples
    --------
    >>> from finstack_quant import econ
    >>> report = econ.explain_forecast({
    ...     "target": "FCF",
    ...     "period": 4,
    ...     "decision": 10,
    ...     "components": [
    ...         {"model": "plan", "weight": 0.8, "forecast": 10},
    ...         {"model": "driver", "weight": 0.2, "forecast": 6, "realized": 5},
    ...     ],
    ...     "actual": {"first": 4, "first_day": 20, "latest": 3, "latest_day": 30},
    ... })
    >>> import numpy as np
    >>> np.testing.assert_allclose([report.forecast, report.error["latest_error"]], [9.2, 6.2], atol=1e-10, rtol=0)
    """
    ...

def evaluate_forecasts(spec: ForecastEvaluationSpec) -> ForecastEvaluation:
    """Compare scheduled borrower forecasts and test predictive accuracy.

    Parameters
    ----------
    spec : ForecastEvaluationSpec
        List at least two unique nonblank model names in comparison order. The key
        "__proto__" is reserved. Supply the expected schedule even for missing or failed
        forecasts. Give issuer, target, unit, slot, scenario, cohort, fiscal origin and
        target period ordinals on a consecutive integer calendar. Use signed days since
        1970-01-01 for the required fiscal closes origin_end and period_end, cutoff,
        decision, issue and publication dates and inclusive as_of date. Each forecast
        references its schedule ID and must be issued by the cutoff before the decision.
        Decisions must follow the previous known fiscal
        close, precede first publication and, for forward horizons, fall on or
        before origin_end. Failures supply a reason instead of a value. Use finite predictions, optional paired interval bounds,
        P10/P50/P90 quantiles and actual releases in the same units. Keep crossed
        true when retaining only the median of crossed forecasts. For inference
        supply base_period before origin and base_id of the corresponding issuer
        and target release in actuals, available by issue day. Set steps to target
        period minus base_period. A steps count alone is unverified. The actual
        selection policy is "latest" (default) or "first". Loss is "absolute" (default)
        or "squared". Optional paired bootstrap uses an unsigned 32-bit seed, at least
        two replications and a positive block_length in fiscal periods. Use a block
        long enough to cover forecast overlap.

    Returns
    -------
    ForecastEvaluation
        Scheduled and matched counts, exclusions, zero-based source indices and release
        provenance. Use ``result.to_errors_table()`` to inspect predictions, issue
        days, actual values and release IDs by schedule and model, or
        ``result.plot.paths()`` to compare levels without dropping missing attempts.
        The counts table tracks each planned model, while matched and
        excluded at the top level count schedule rows. Models share a common sample
        at the latest complete cutoff within a slot. Bias is forecast minus actual.
        Quantile scores report coverage and pinball loss. Mincer-Zarnowitz calibration tests
        intercept zero and slope one. Diebold-Mariano comparisons subtract second model
        loss from first, so negative differences favour the first model. Relative
        improvement is the fraction of second-model loss saved. Inference requires
        one verified depth across the matched sample. Bartlett covariance includes
        calendar lags through tested_depth minus one. Paired tests use the
        Harvey-Leybourne-Newbold adjustment for consecutive origins and asymptotic
        inference for gapped origins. Pairwise p-values are unadjusted for multiple
        comparisons. Cohort comparisons weight issuers equally. The optional bootstrap
        draws contiguous fiscal periods across issuers for 95% percentile bounds.
        Unsupported timing or insufficient support leaves inference unavailable with
        a reason. Current-period and post-close estimates receive descriptive scores.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The schedule, keys, labels, dates, horizons, bounds, values or bootstrap controls
        are invalid, or the request exceeds the workspace limit.
    RuntimeError
        An error or summary cannot be represented in finite precision.

    Sources
    -------
    - Diebold and Mariano (1995). Comparing Predictive Accuracy.
      https://doi.org/10.1080/07350015.1995.10524599
    - Harvey, Leybourne and Newbold (1997). Testing the Equality of Prediction Mean Squared
      Errors.
      https://doi.org/10.1016/S0169-2070%2896%2900719-4

    docs/REFERENCES.md#econ-evaluation
    docs/REFERENCES.md#econ-forecast-tests

    Examples
    --------
    >>> from finstack_quant import econ
    >>> result = econ.evaluate_forecasts({
    ...     "as_of": 290,
    ...     "models": ["challenger", "management", "seasonal"],
    ...     "schedule": [
    ...         {
    ...             "id": "q3",
    ...             "issuer": "A",
    ...             "target": "revenue",
    ...             "unit": "USDm",
    ...             "origin": 2,
    ...             "origin_end": 180,
    ...             "period": 3,
    ...             "period_end": 270,
    ...             "decision": 180,
    ...             "cutoff": 179,
    ...             "slot": "review",
    ...             "scenario": "base",
    ...             "cohort": "industrial",
    ...         }
    ...     ],
    ...     "forecasts": [
    ...         {"schedule_id": "q3", "model": "management", "issued": 179, "value": 110},
    ...         {"schedule_id": "q3", "model": "seasonal", "issued": 176, "value": 96},
    ...         {"schedule_id": "q3", "model": "challenger", "issued": 178, "value": 101},
    ...     ],
    ...     "actuals": [
    ...         {
    ...             "id": "initial",
    ...             "issuer": "A",
    ...             "target": "revenue",
    ...             "period": 3,
    ...             "available": 280,
    ...             "value": 100,
    ...         }
    ...     ],
    ... })
    >>> result.summaries[0].scores["challenger"]["mae"]
    1.0
    >>> result.summaries[0].comparisons[0]["mean_difference"]
    -9.0
    """
    ...

def evaluate_events(spec: EventEvaluationSpec) -> EventEvaluation:
    """Evaluate event probabilities and review decisions under a shared capacity limit.

    Parameters
    ----------
    spec : EventEvaluationSpec
        Outcome label, positive review capacity per decision date, inclusive as_of
        cutoff and one row per entity and decision. Use YYYY-MM-DD strings for dates.
        Each row includes a probability in [0, 1], maturity, segment, vintage and
        policy_flag. Pair override_flag with override_reason. Training must precede
        the decision. Outcome availability defaults to maturity and censored defaults
        to False. An uncensored mature row without an event date records no event.
        The model ranks probabilities from high to low with ties broken by entity.
        Policy queues take flagged entities in lexical order. Pending outcomes keep
        their place in the queue and are excluded from scores.

    Returns
    -------
    EventEvaluation
        Probability scores overall and by segment, vintage and optional grade, including
        Brier score and area under the ROC curve, review outcomes for model, policy and
        override decisions, and row-level decisions and exclusions. Rates are fractions
        and lead times are days.
        Undefined metrics are None, including log loss for impossible observed outcomes.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Probabilities, dates, keys, labels or capacity are invalid, an override lacks
        a documented reason, or the request exceeds the workspace limit.
    RuntimeError
        A score cannot be represented in finite precision.

    Sources
    -------
    - Basel Committee on Banking Supervision (2005). Studies on the Validation of Internal Rating
      Systems.
      https://www.bis.org/publications/studies-validation-internal-rating-systems-revised

    docs/REFERENCES.md#econ-evaluation

    Examples
    --------
    >>> from finstack_quant import econ
    >>> common = {"decision": "2025-01-01", "maturity": "2025-01-31", "segment": "trade", "vintage": "2025Q1"}
    >>> result = econ.evaluate_events({
    ...     "as_of": "2025-01-31",
    ...     "capacity": 1,
    ...     "outcome": "deterioration",
    ...     "rows": [
    ...         {**common, "entity": "A", "probability": 0.8, "policy_flag": False, "event_date": "2025-01-11"},
    ...         {**common, "entity": "B", "probability": 0.2, "policy_flag": True},
    ...     ],
    ... })
    >>> result["overall"]["observed"]
    1
    >>> import numpy as np
    >>> np.testing.assert_allclose(result["overall"]["brier"], 0.04, atol=1e-10, rtol=0)
    """
    ...

def nowcast_table(fit: NowcastFit) -> ArrowTable:
    """Tabulate a nowcast: one row per quarterly target estimate.

    Parameters
    ----------
    fit : NowcastFit
        Complete result of :func:`nowcast`. Keep each target row with its observation status and
        the covariance entries used for its standard error.

    Returns
    -------
    ArrowTable
        Columns ``period`` (fiscal quarter ordinal), ``target``, ``value``
        (latest outcome or estimate, series units), ``observed`` (whether
        ``value`` is a released outcome), ``months_observed`` (most visible
        months of the quarter among the target's equations; null for an
        observed outcome), ``std_error`` (square root of the joint covariance
        diagonal; null without one) and ``reason``.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``NowcastFit`` schema.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> fit = {
    ...     "means": [0.01],
    ...     "covariance": [0.25],
    ...     "rows": [
    ...         {
    ...             "period": 8,
    ...             "target": "output",
    ...             "value": 0.01,
    ...             "observed_id": None,
    ...             "equations": [],
    ...             "update": None,
    ...             "update_reason": None,
    ...             "reason": None,
    ...         }
    ...     ],
    ...     "errors": 0,
    ...     "attempts": [],
    ...     "error_periods": [],
    ...     "excluded_error_periods": [],
    ...     "reason": None,
    ... }
    >>> econ.nowcast_table(fit).to_pandas()["std_error"].tolist()
    [0.5]
    """
    ...

def conditional_var_table(fit: ConditionalVarFit) -> ArrowTable:
    """Tabulate conditional VAR driver means: one row per path and fiscal quarter.

    Parameters
    ----------
    fit : ConditionalVarFit
        Complete result of :func:`conditional_var`. Include the base path and scenario paths
        with quarterly means in the same driver order. Each path starts at its own ``first``
        quarter.

    Returns
    -------
    ArrowTable
        Columns ``path`` (scenario name, ``"base"`` first), ``period`` (fiscal
        quarter ordinal from each path's ``first``) and one column per driver
        label, in the path's driver order, holding the driver mean in original
        units. Rows run in path order, then ascending quarter.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``ConditionalVarFit`` schema, the paths
        disagree on drivers, a path's means are not whole quarters, or a driver
        is named ``path`` or ``period``.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> history = [(t, [((3 * t + 1) % 7) * 0.01]) for t in range(1, 13)]
    >>> fit = econ.conditional_var({"names": ["orders"], "history": history, "current": 12, "end": 13, "scenarios": []})
    >>> table = econ.conditional_var_table(fit).to_pandas()
    >>> list(table.columns), table["period"].tolist()
    (['path', 'period', 'orders'], [12, 13])
    """
    ...

def event_reviews_table(evaluation: EventEvaluation) -> ArrowTable:
    """Tabulate review outcomes of an event evaluation: one row per group and rule.

    Parameters
    ----------
    evaluation : EventEvaluation
        Complete result of :func:`evaluate_events`. Keep the overall, segment, vintage and grade
        summaries together so each review rule uses the same decision cutoff.

    Returns
    -------
    ArrowTable
        Columns ``dimension`` (``overall``, ``segment``, ``vintage`` or
        ``grade``), ``group`` (the segment, vintage or grade key; ``all`` for
        ``overall``), ``rule`` (``model``, ``policy`` or ``overridden``),
        ``reviewed``, ``hits``, ``false_alerts``, ``missed``, ``precision``,
        ``recall`` and ``mean_lead_days`` (calendar days from review to event
        over hits; null without hits). Overall rows come first, then
        segments, vintages and grades in key order.

    Raises
    ------
    TypeError
        If ``evaluation`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``evaluation`` does not match the ``EventEvaluation`` schema.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> common = {"decision": "2025-01-01", "maturity": "2025-01-31", "segment": "trade", "vintage": "2025Q1"}
    >>> result = econ.evaluate_events({
    ...     "as_of": "2025-01-31",
    ...     "capacity": 1,
    ...     "outcome": "deterioration",
    ...     "rows": [
    ...         {**common, "entity": "A", "probability": 0.8, "policy_flag": False, "event_date": "2025-01-11"},
    ...         {**common, "entity": "B", "probability": 0.2, "policy_flag": True},
    ...     ],
    ... })
    >>> reviews = econ.event_reviews_table(result).to_pandas()
    >>> overall = reviews[reviews["dimension"] == "overall"].set_index("rule")
    >>> overall[["hits", "false_alerts"]].values.tolist()
    [[1, 0], [0, 1], [0, 1]]
    >>> float(overall.loc["model", "mean_lead_days"])
    10.0
    """
    ...
