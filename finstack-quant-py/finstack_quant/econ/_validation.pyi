"""Ordered validation, predictive calibration and regularized regression."""

from __future__ import annotations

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
        Frozen forecasts, matched release history and named models on a common quarterly or monthly
        schedule.

    Returns
    -------
    EncompassingFit
        Directional regression estimates and evidence for each matched sample. Unverified depths suppress
        inference.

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
