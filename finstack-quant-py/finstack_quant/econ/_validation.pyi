"""Ordered validation, predictive calibration and regularized regression."""

from __future__ import annotations

from finstack_quant.core.table import ArrowTable

from finstack_quant._wire.econ import (
    EncompassingFit,
    EncompassingSpec,
    FoldsFit,
    FoldsSpec,
    ModelConfidenceSetFit,
    ModelConfidenceSetSpec,
    PenalizedFit,
    PenalizedSpec,
    PredictPenalizedFit,
    PredictPenalizedSpec,
    RecalibrateFit,
    RecalibrateSpec,
)

def encompassing(spec: EncompassingSpec) -> EncompassingFit:
    """Test whether residuals from one forecast contain information from another.

    Parameters
    ----------
    spec : EncompassingSpec
        Frozen forecasts, matched release history and named models on a common fiscal ordinal
        schedule.

    Returns
    -------
    EncompassingFit
        Directional regression estimates and evidence for each matched sample, including Holm
        step-down ``adjusted_p_value`` across each group's available tests. Unverified depths
        suppress inference.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("encompassing_spec.schema.json"))["examples"][0]
    >>> result = econ.encompassing(spec)
    >>> bool(result)
    True
    """
    ...

def folds(spec: FoldsSpec) -> FoldsFit:
    """Build chronological training and validation folds with an issuer holdout.

    Parameters
    ----------
    spec : FoldsSpec
        Observation periods, outcome ends and publication dates on one ordinal grid, validation origins,
        holdout names and gap in periods.

    Returns
    -------
    FoldsFit
        Original training and validation row positions and exclusions for each cutoff.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("folds_spec.schema.json"))["examples"][0]
    >>> result = econ.folds(spec)
    >>> bool(result)
    True
    """
    ...

def model_confidence_set(spec: ModelConfidenceSetSpec) -> ModelConfidenceSetFit:
    """Identify models retained by a range test for equal predictive accuracy.

    Parameters
    ----------
    spec : ModelConfidenceSetSpec
        Named forecasts, outcomes, confidence level and block bootstrap settings. Block lengths count
        consecutive origins.

    Returns
    -------
    ModelConfidenceSetFit
        Model elimination sequence and retained competitors on matched dates, or reasons the test is
        unavailable.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("model_confidence_set_spec.schema.json"))["examples"][0]
    >>> result = econ.model_confidence_set(spec)
    >>> bool(result)
    True
    """
    ...

def penalized(spec: PenalizedSpec) -> PenalizedFit:
    """Select a ridge, lasso or elastic net regression on ordered validation folds.

    Parameters
    ----------
    spec : PenalizedSpec
        Row-aligned predictors and outcomes, fold settings, mixing fraction from zero for ridge to one for
        lasso, penalties and training-only imputation choice.

    Returns
    -------
    PenalizedFit
        Validation errors and a refitted model with original-unit coefficients and training transformations.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("penalized_spec.schema.json"))["examples"][0]
    >>> result = econ.penalized(spec)
    >>> bool(result)
    True
    """
    ...

def predict_penalized(spec: PredictPenalizedSpec) -> PredictPenalizedFit:
    """Apply a fitted penalized regression to new observations.

    Parameters
    ----------
    spec : PredictPenalizedSpec
        Saved model, matching column names and new rows in training units. Missing cells require fitted
        imputation.

    Returns
    -------
    PredictPenalizedFit
        Predictions in response units in input order.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("predict_penalized_spec.schema.json"))["examples"][0]
    >>> result = econ.predict_penalized(spec)
    >>> bool(result)
    True
    """
    ...

def recalibrate(spec: RecalibrateSpec) -> RecalibrateFit:
    """Estimate asymmetric forecast bounds from comparable earlier errors.

    Parameters
    ----------
    spec : RecalibrateSpec
        A forecast archive for one model, current schedule identifier, comparable month masks and lags,
        window and minimum sample sizes.

    Returns
    -------
    RecalibrateFit
        Original and calibrated intervals in outcome units with support counts and missing-result reasons.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Required fields, sample dimensions or numerical settings are invalid.
    RuntimeError
        The calculation fails a numerical or convergence check.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("recalibrate_spec.schema.json"))["examples"][0]
    >>> result = econ.recalibrate(spec)
    >>> bool(result)
    True
    """
    ...

def penalized_table(fit: PenalizedFit) -> ArrowTable:
    """Tabulate a penalized fit's path: one row per penalty, strongest first.

    Parameters
    ----------
    fit : PenalizedFit
        Result of :func:`penalized`.

    Returns
    -------
    ArrowTable
        Columns ``lambda`` (regularization strength), ``selected`` (True on the
        point used for prediction), ``validation_mse`` (equal-date average
        validation error in squared response units, null without validation),
        ``objective``, ``intercept`` (original units) and one slope column per
        predictor in ``model["names"]`` order (original units per predictor unit).

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``PenalizedFit`` schema, a path point does not
        hold one slope per predictor, or a predictor repeats a key column.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> fit = json.loads(econ.schema.get("penalized_fit.schema.json"))["examples"][0]
    >>> table = econ.penalized_table(fit).to_pandas()
    >>> list(table.columns) == [
    ...     "lambda",
    ...     "selected",
    ...     "validation_mse",
    ...     "objective",
    ...     "intercept",
    ...     *fit["model"]["names"],
    ... ]
    True
    >>> int(table["selected"].sum()) == 1
    True
    """
    ...

def encompassing_table(fit: EncompassingFit) -> ArrowTable:
    """Tabulate forecast encompassing tests: one row per group and ordered model pair.

    Parameters
    ----------
    fit : EncompassingFit
        Result of :func:`encompassing`.

    Returns
    -------
    ArrowTable
        One row per group and ordered model pair. Columns ``group`` (zero-based
        forecast series in summary order), ``baseline``, ``challenger``,
        ``intercept`` (target units), ``slope`` (challenger weight),
        ``std_error``, ``p_value`` (two-sided, unadjusted),
        ``adjusted_p_value`` (Holm step-down across the group's available tests)
        and ``unavailable`` (why a test is withheld). Absent estimates are null.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``EncompassingFit`` schema.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> fit = json.loads(econ.schema.get("encompassing_fit.schema.json"))["examples"][0]
    >>> table = econ.encompassing_table(fit).to_pandas()
    >>> list(table.columns)[:3] == ["group", "baseline", "challenger"]
    True
    >>> len(table) == sum(len(g["tests"]) for g in fit["groups"])
    True
    """
    ...

def model_confidence_set_table(fit: ModelConfidenceSetFit) -> ArrowTable:
    """Tabulate the elimination steps of a model confidence set.

    Parameters
    ----------
    fit : ModelConfidenceSetFit
        Result of :func:`model_confidence_set`.

    Returns
    -------
    ArrowTable
        One row per group and range test. Columns ``group`` (zero-based forecast
        series in summary order), ``step`` (from one), ``statistic`` (maximum
        studentized loss difference), ``p_value``, ``adjusted_p_value`` (running
        maximum) and ``eliminated`` (model removed at this step, null when the
        test stopped without rejection).

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``ModelConfidenceSetFit`` schema.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> fit = json.loads(econ.schema.get("model_confidence_set_fit.schema.json"))["examples"][0]
    >>> table = econ.model_confidence_set_table(fit).to_pandas()
    >>> list(table.columns) == ["group", "step", "statistic", "p_value", "adjusted_p_value", "eliminated"]
    True
    >>> len(table) == sum(len(g["tests"]) for g in fit["groups"])
    True
    """
    ...
