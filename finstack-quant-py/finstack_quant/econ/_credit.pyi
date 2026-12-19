"""Survival analysis, competing exits and ordered grade transitions."""

from __future__ import annotations

from finstack_quant._wire.econ import (
    CompetingRisksFit,
    CompetingRisksSpec,
    EvaluateMigrationFit,
    EvaluateMigrationSpec,
    EvaluateSurvivalFit,
    EvaluateSurvivalSpec,
    FacilityPathFit,
    FacilityPathSpec,
    MigrationFit,
    MigrationSpec,
    PredictMigrationFit,
    PredictMigrationSpec,
    PredictSurvivalFit,
    PredictSurvivalSpec,
    SurvivalFit,
    SurvivalSpec,
)

def competing_risks(spec: CompetingRisksSpec) -> CompetingRisksFit:
    """Fit conditional exit probabilities for borrowers or individual facilities.

    Parameters
    ----------
    spec : CompetingRisksSpec
        At-risk observations, outcome causes and predictors available at the start of each period. Keep
        borrower and facility histories separate.

    Returns
    -------
    CompetingRisksFit
        Multinomial hazard coefficients and estimation diagnostics relative to continued exposure.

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
    >>> spec = json.loads(econ.schema.get("competing_risks_spec.schema.json"))["examples"][0]
    >>> result = econ.competing_risks(spec)
    >>> bool(result)
    True
    """
    ...

def evaluate_migration(spec: EvaluateMigrationSpec) -> EvaluateMigrationFit:
    """Evaluate frozen rating forecasts against matured borrower outcomes.

    Parameters
    ----------
    spec : EvaluateMigrationSpec
        Grade distributions, observed transitions and issuer identifiers on the same ordered rating scale.

    Returns
    -------
    EvaluateMigrationFit
        Transition counts, probabilistic scores and calibration diagnostics.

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
    >>> spec = json.loads(econ.schema.get("evaluate_migration_spec.schema.json"))["examples"][0]
    >>> result = econ.evaluate_migration(spec)
    >>> bool(result)
    True
    """
    ...

def evaluate_survival(spec: EvaluateSurvivalSpec) -> EvaluateSurvivalFit:
    """Compare survival predictions with observed events and censored histories.

    Parameters
    ----------
    spec : EvaluateSurvivalSpec
        Dated probability forecasts and follow-up through the scoring cutoff with issuer identifiers for
        repeated observations.

    Returns
    -------
    EvaluateSurvivalFit
        Horizon-specific calibration and discrimination with censoring and support diagnostics.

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
    >>> spec = json.loads(econ.schema.get("evaluate_survival_spec.schema.json"))["examples"][0]
    >>> result = econ.evaluate_survival(spec)
    >>> bool(result)
    True
    """
    ...

def facility_path(spec: FacilityPathSpec) -> FacilityPathFit:
    """Project one loan's exits using the borrower's quarterly default probabilities.

    Parameters
    ----------
    spec : FacilityPathSpec
        Match the borrower issuer and loan owner. Supply the loan's first risk quarter
        as an integer ordinal, one-based age at the first projection and contractual
        term in quarters. Align the forecast origin, horizon and scenario of the two
        paths. The borrower path has default alone. Fit refinancing then prepayment on
        open pre-maturity quarters conditional on borrower survival. Probabilities are
        fractions. The caller verifies that the loan was open at the start.

    Returns
    -------
    FacilityPathFit
        Quarterly survival and cumulative incidence in default, maturity, refinancing
        and prepayment order. Borrower default takes precedence at maturity. Subsequent
        rows hold the final incidence and zero exposure.

    Raises
    ------
    TypeError
        The specification is not a serializable dictionary.
    ValueError
        Keys, dates, ages, cause order, dimensions or probabilities are inconsistent.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("facility_path_spec.schema.json"))["examples"][0]
    >>> result = econ.facility_path(spec)
    >>> import numpy as np
    >>> np.testing.assert_allclose(result["curve"][1]["incidence"][0], 0.208, atol=1e-10, rtol=0)
    >>> result["curve"][1]["survival"]
    0.0
    """
    ...

def migration(spec: MigrationSpec) -> MigrationFit:
    """Estimate ordered borrower grade changes conditional on survival.

    Parameters
    ----------
    spec : MigrationSpec
        Borrower observations, surviving grades ordered best to worst, starting grades, predictors and
        training cutoff.

    Returns
    -------
    MigrationFit
        Ordered probit slopes, grade thresholds and estimation evidence.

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
    >>> spec = json.loads(econ.schema.get("migration_spec.schema.json"))["examples"][0]
    >>> result = econ.migration(spec)
    >>> bool(result)
    True
    """
    ...

def predict_migration(spec: PredictMigrationSpec) -> PredictMigrationFit:
    """Project rating probabilities with an absorbing default state.

    Parameters
    ----------
    spec : PredictMigrationSpec
        Fitted grade model and future paths with matching borrower population and default probabilities in
        decimal units.

    Returns
    -------
    PredictMigrationFit
        Transition probabilities by horizon including default.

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
    >>> spec = json.loads(econ.schema.get("predict_migration_spec.schema.json"))["examples"][0]
    >>> result = econ.predict_migration(spec)
    >>> bool(result)
    True
    """
    ...

def predict_survival(spec: PredictSurvivalSpec) -> PredictSurvivalFit:
    """Accumulate conditional hazards along a future predictor path.

    Parameters
    ----------
    spec : PredictSurvivalSpec
        A fitted hazard model and ordered scenario predictors in training units for each projection period.

    Returns
    -------
    PredictSurvivalFit
        Conditional exit probabilities, survival and cumulative incidence for each cause.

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
    >>> spec = json.loads(econ.schema.get("predict_survival_spec.schema.json"))["examples"][0]
    >>> result = econ.predict_survival(spec)
    >>> bool(result)
    True
    """
    ...

def survival(spec: SurvivalSpec) -> SurvivalFit:
    """Estimate nonparametric survival and cumulative incidence with competing exits.

    Parameters
    ----------
    spec : SurvivalSpec
        Dated risk histories with observed exit causes and censoring. Use one time grid and one risk
        population.

    Returns
    -------
    SurvivalFit
        Risk counts, survival and cause-specific cumulative probabilities by period.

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
    >>> spec = json.loads(econ.schema.get("survival_spec.schema.json"))["examples"][0]
    >>> result = econ.survival(spec)
    >>> bool(result)
    True
    """
    ...
