"""Point-in-time samples, forecasts and evaluation functions from evaluation.rs."""

from __future__ import annotations

from finstack_quant._wire.econ import (
    EventEvaluation,
    EventEvaluationSpec,
    ExplanationSpec,
    ForecastEvaluation,
    ForecastEvaluationSpec,
    ForecastExplanation,
    ForecastRun,
    QuarterlyForecastSpec,
    Sample,
    SampleSpec,
)

def sample(spec: SampleSpec) -> Sample:
    """Select the latest available panel records and compute exact-period changes.

    Parameters
    ----------
    spec : SampleSpec
        Column names and units, peer IDs, and complete row revisions with unique IDs.
        Give each row one finite value or None per column. Use signed integer days
        since 1970-01-01 for period_end, available, data_cutoff and as_of. Include
        only periods ending by data_cutoff and releases available by as_of.
        Periods are integer ordinals. Lag and lead distances are positive period counts.

    Returns
    -------
    Sample
        Selected rows and their zero-based source indices. Positions and exclusions
        follow the original input order. Presence masks, lags, leads, differences and
        missing-value reasons follow selected row and column order. Differences use
        current minus lagged values in the input units. Absent periods leave None cells.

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
    """
    ...

def forecast(spec: QuarterlyForecastSpec) -> ForecastRun:
    """Generate borrower forecasts from the releases available at each decision.

    Parameters
    ----------
    spec : QuarterlyForecastSpec
        Supply issuers, models, decisions, targets and historical releases in one
        reporting basis per series name. Each decision has a unique ID, a recurring
        slot, an origin fiscal quarter ordinal (Q1 divisible by four) and distinct
        horizons of 0 to 40 quarters from that origin. Zero requests a current or
        post-close estimate. Forward horizons need a decision by the origin close
        and fiscal ends in calendar. Dates are signed days since 1970-01-01. The
        inclusive cutoff must precede the decision, which must precede the first
        actual release.

        Use external guidance names or the built-in models "seasonal", "arima",
        "dynamic", "nardl", "pooled", "mixed", "within" and "quantile". Model names must be distinct
        and cannot be "__proto__". Seasonal uses the corresponding quarter one year
        earlier. Training expands by default or uses window quarters. Supply membership
        for peer comparisons. Panel fits cluster by issuer by default. Set two_way for
        issuer and period clustering. The optional direct quantile bootstrap requires
        at least two replications. When clustering, give one code per calendar row.

        List macro drivers in path order and supply their releases under entity "macro".
        The VAR lag limit max_lags defaults to one. Optional nowcast uses monthly
        indicators. For a mixed-frequency factor fit set nowcast.factor, supply the measurement
        rules in factor.series and leave nowcast.rules empty. Bridge or factor uncertainty requires matching months and
        lags. Inspect nowcast.attempts for each historical cutoff, first-release IDs,
        status and exclusion reason. A comparable failed refit withholds covariance
        and dependent simulation while preserving the current nowcast. Supply
        previous_cutoff on a decision for revisions, news and refit contributions
        or an update_reason. Scenario restrictions supply levels or additive changes in driver
        units, with variance in squared units. Zero variance fixes the coordinate.
        Optional simulation needs an unsigned 32-bit seed and at least two replications.
        It omits paths unless retain_draws is true. Combine named models with "equal"
        or "inverse_mse" weights. The combination window defaults to eight matched
        decisions. A distributional combination requires simulated dynamic and pooled
        forecasts. Actual release policy is "latest" by default or "first".

    Returns
    -------
    ForecastRun
        Decisions retain selected sources, fitted model diagnostics and driver paths.
        A decision's source_ids cover its latest snapshot. Each fit's evidence.kind
        selects a dynamic equation, panel estimates or a direct quantile fit.
        For direct quantiles, evidence.lineage records features, labels and current
        as zero-based positions in its release_ids. Look up these IDs in the supplied archive.
        Historical exclusion reasons follow the input calendar order.
        Each row's point holds the schedule ID, model, issue day, value in target
        units, quantiles and crossing flag. An unsupported point has a None value
        and a reason. The row records source_available separately from issue day
        and reserves distribution for simulation diagnostics. Pass the selected
        points as forecasts to evaluate_forecasts with schedule, actuals, model
        order and scoring date. Keep base releases in actuals alongside outcomes.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Issuers, names, dates, model choices, sample controls or release values are
        invalid or the request exceeds the workspace limit.
    RuntimeError
        A numerical result cannot be represented in finite precision.

    Sources
    -------
    docs/REFERENCES.md#econ-forecast

    Examples
    --------
    >>> from finstack_quant import econ
    >>> run = econ.forecast({
    ...     "issuers": ["A"],
    ...     "decisions": [
    ...         {
    ...             "id": "q1",
    ...             "origin": 4,
    ...             "period_end": 50,
    ...             "decision": 49,
    ...             "cutoff": 48,
    ...             "slot": "close",
    ...             "horizons": [0],
    ...         }
    ...     ],
    ...     "targets": [{"name": "fcf", "unit": "USD", "higher_better": True}],
    ...     "releases": [
    ...         {
    ...             "id": "r",
    ...             "entity": "A",
    ...             "name": "fcf",
    ...             "period": 0,
    ...             "period_end": 1,
    ...             "available": 2,
    ...             "value": 12.0,
    ...         }
    ...     ],
    ...     "models": ["seasonal"],
    ... })
    >>> points = [row["point"] for row in run["rows"]]
    >>> points[0]["value"]
    12.0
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
        Original blend and model contributions in target units. Change is updated
        minus original, decomposed into revisions, news, assumptions, refit, reweighting
        and membership changes. Errors are forecast minus actual. Reruns separate driver
        and borrower errors. Missing reruns leave the corresponding error unattributed.
        The release revision equals first minus latest actual. Unavailable totals are None.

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
    >>> round(report["forecast"], 2), round(report["latest_error"], 2)
    (9.2, 6.2)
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
        target period ordinals. Frequency is "quarterly" by default or "monthly". Use
        signed days since 1970-01-01 for the required fiscal closes origin_end and
        period_end, cutoff, decision, issue and publication dates and inclusive as_of
        date. Each forecast references its schedule ID and must be issued by the
        cutoff before the decision. Decisions must follow the previous known fiscal
        close, precede first publication and, for forward horizons, fall on or
        before origin_end. Failures supply a reason
        instead of a value. Use finite predictions, optional paired interval bounds,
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
        provenance. The counts table tracks each planned model, while matched and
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
    >>> result["summaries"][0]["scores"]["challenger"]["mae"]
    1.0
    >>> result["summaries"][0]["comparisons"][0]["mean_difference"]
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
    >>> result["overall"]["observed"], round(result["overall"]["brier"], 3)
    (1, 0.04)
    """
    ...
