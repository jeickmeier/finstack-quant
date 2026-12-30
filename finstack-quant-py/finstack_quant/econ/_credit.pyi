"""Survival analysis, competing exits and ordered grade transitions.

>>> import json
>>> from finstack_quant import econ
>>> sample = json.loads(econ.schema.get("survival_spec.schema.json"))["examples"][0]
>>> econ.survival(sample)["at_risk"]
[6, 3]
"""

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
        Supply a survival sample with one finite x row per quarter in names order, known before the
        quarter. Set duration to include log age in quarters. Use nonnegative ridge on the raw slopes
        (zero disables shrinkage). For fixed-term facilities, set positive maturity_age in quarters and
        include maturity and at least one other cause. Omit maturity_age to estimate every exit.

    Returns
    -------
    CompetingRisksFit
        Log odds relative to continued exposure. Rows follow cause order, excluding deterministic
        maturity. Each row lists the intercept, named slopes and optional log-age slope. Counts start
        with continued exposure and include all causes.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Histories violate release or term rules, predictors do not match names, training lacks a
        reference outcome or fitted cause, or unpenalized outcomes are separated.
    RuntimeError
        The hazard optimizer fails to converge or fitted scores exceed finite range.

    Sources
    -------
    - Heyard et al. (2019). Dynamic clinical prediction models for discrete time-to-event data
      with competing risks.
      https://doi.org/10.1002/bimj.201700259

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("competing_risks_spec.schema.json"))["examples"][0]
    >>> result = econ.competing_risks(spec)
    >>> result["counts"]
    [5, 2, 2]
    """
    ...

def evaluate_migration(spec: EvaluateMigrationSpec) -> EvaluateMigrationFit:
    """Evaluate frozen rating forecasts against matured borrower outcomes.

    Parameters
    ----------
    spec : EvaluateMigrationSpec
        Supply 2 to 32 performing grades, best first, and one forecast per issuer and origin quarter.
        Use zero-based start and end indices and probabilities summing to one with default last. Set a
        positive horizon in quarters. Supply end and available together, with release at or after
        origin + horizon. Only outcomes released by as_of enter scores.

    Returns
    -------
    EvaluateMigrationFit
        Observed and expected counts by starting and ending grade, scored row indices, Brier loss with
        issuer-clustered uncertainty, log loss in nats and downgrade AUC. A zero probability on a
        realized grade increments impossible and leaves log_loss as None. AUC requires both classes.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Grade histories conflict, a decision repeats, a release precedes maturity or the probability
        vector is invalid.
    RuntimeError
        Losses or clustered uncertainty cannot be represented.

    Sources
    -------
    - Brier (1950). Verification of Forecasts Expressed in Terms of Probability.
      https://journals.ametsoc.org/view/journals/mwre/78/1/1520-0493_1950_078_0001_vofeit_2_0_co_2.xml

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("evaluate_migration_spec.schema.json"))["examples"][0]
    >>> result = econ.evaluate_migration(spec)
    >>> result["grades"], result["scored_rows"]
    (['A', 'B', 'default'], [0, 1, 2])
    """
    ...

def evaluate_survival(spec: EvaluateSurvivalSpec) -> EvaluateSurvivalFit:
    """Compare survival predictions with observed events and censored histories.

    Parameters
    ----------
    spec : EvaluateSurvivalSpec
        Supply one probability in [0, 1] per issuer or facility and origin, a positive horizon in
        quarters and a common cause. Borrowers allow only default and omit facility. Supply
        trained_through no later than origin and observed quarters to first exit, censoring or
        horizon. Report available at or after origin + observed. Both origin + horizon and available
        must be at most as_of to score, even for early exits. Keep censored rows and consistent
        first-exit dates and causes across mature origins.

    Returns
    -------
    EvaluateSurvivalFit
        Horizon-specific calibration and discrimination with censoring and support diagnostics. Exits
        precede censoring at a tied close. Without censoring support through the horizon, incidence,
        Brier score and AUC are absent. AUC also requires cases and controls.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        A probability or follow-up length is out of range, an entity and origin repeat, training uses
        future data, release precedes follow-up or first exits conflict.
    RuntimeError
        The forecast mean or censoring-adjusted scores overflow.

    Sources
    -------
    - Van Geloven et al. (2022). Validation of prediction models in the presence of competing
      risks: a guide through modern methods.
      https://doi.org/10.1136/bmj-2021-069249

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("evaluate_survival_spec.schema.json"))["examples"][0]
    >>> result = econ.evaluate_survival(spec)
    >>> result["count"], result["censored"], result["pending"]
    (6, 1, 0)
    """
    ...

def facility_path(spec: FacilityPathSpec) -> FacilityPathFit:
    """Project one loan's exits using the borrower's quarterly default probabilities.

    Parameters
    ----------
    spec : FacilityPathSpec
        Match the borrower issuer and loan owner. Supply the loan's first risk quarter
        as an integer ordinal, one-based age at the first projection and contractual
        term in quarters. Set entry to borrower as_of + 2 - start and at most maturity_age.
        Align the origin, horizon and scenario of both paths. The borrower path has
        default alone. Fit refinancing and prepayment in that order on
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

    Sources
    -------
    - Underlying survival model from Heyard et al. (2019). Dynamic clinical prediction models for
      discrete time-to-event data with competing risks.
      https://doi.org/10.1002/bimj.201700259

    docs/REFERENCES.md#econometrics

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
        List 2 to 32 performing grades from best to worst. Supply one row per issuer and origin quarter
        with zero-based start and finite x in names order. The starting grade enters automatically. Pair
        the next grade end (default follows the last grade) with available at or after origin + 1, or
        omit both. Only survivors released by as_of enter estimation. Set nonnegative ridge on
        standardized slopes, zero for no penalty.

    Returns
    -------
    MigrationFit
        Ordered probit slopes in original units, starting grade first, increasing cutpoints, zero-based
        training indices and counts of excluded defaults and pending outcomes.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Borrower histories conflict, predictors are incomplete, an ending grade lacks surviving
        observations or the design lacks support.
    RuntimeError
        The probit optimizer fails to converge or scores lose precision in the original units.

    Sources
    -------
    - Nickell, Perraudin and Varotto (2001). Stability of ratings transitions.
      https://www.bankofengland.co.uk/-/media/boe/files/working-paper/2001/stability-of-ratings-transitions.pdf

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("migration_spec.schema.json"))["examples"][0]
    >>> result = econ.migration(spec)
    >>> result["training_rows"]
    [0, 1, 2, 3, 4, 5, 6, 7]
    """
    ...

def predict_migration(spec: PredictMigrationSpec) -> PredictMigrationFit:
    """Project rating probabilities with an absorbing default state.

    Parameters
    ----------
    spec : PredictMigrationSpec
        Supply a migration fit and one finite x row per future quarter, in fitted names order and units.
        Use a borrower default_risk path from predict_survival with matching as_of quarter, nonblank
        scenario and horizon. Its only cause must be default. Use conditional hazards in [0, 1] shared
        across performing grades.

    Returns
    -------
    PredictMigrationFit
        Cumulative transition matrices starting at one quarter. Rows index original grades, columns
        index horizon grades and default is last on both axes and absorbing.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        The fit, labels, exposures or path dimensions disagree, or survival is inconsistent with the
        default hazards.
    RuntimeError
        Projection loses probability mass or a grade score exceeds finite range.

    Sources
    -------
    - Nickell, Perraudin and Varotto (2001). Stability of ratings transitions.
      https://www.bankofengland.co.uk/-/media/boe/files/working-paper/2001/stability-of-ratings-transitions.pdf

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("predict_migration_spec.schema.json"))["examples"][0]
    >>> result = econ.predict_migration(spec)
    >>> result["transitions"][0][-1]
    [0.0, 0.0, 1.0]
    """
    ...

def predict_survival(spec: PredictSurvivalSpec) -> PredictSurvivalFit:
    """Accumulate conditional hazards along a future predictor path.

    Parameters
    ----------
    spec : PredictSurvivalSpec
        Supply a competing_risks fit, a nonblank scenario and one-based entry age in quarters no later
        than any fixed maturity. Repeat the fitted names and provide one finite x row per future quarter
        in those units and order. Omit the intercept and log age from x. Use empty rows if there are no
        named predictors.

    Returns
    -------
    PredictSurvivalFit
        Conditional hazards, survival and cumulative incidence as fractions in fitted cause order,
        starting at step one. At fixed maturity, remaining exposure pays off. Later hazards and survival
        are zero.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        The fitted counts or coefficients are invalid, the scenario is blank, the opening age is invalid
        or the predictor path is empty, nonfinite or misaligned.
    RuntimeError
        A projected logit score exceeds finite range.

    Sources
    -------
    - Heyard et al. (2019). Dynamic clinical prediction models for discrete time-to-event data
      with competing risks.
      https://doi.org/10.1002/bimj.201700259

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("predict_survival_spec.schema.json"))["examples"][0]
    >>> result = econ.predict_survival(spec)
    >>> result["population"], result["causes"]
    ('borrower', ['default'])
    """
    ...

def survival(spec: SurvivalSpec) -> SurvivalFit:
    """Estimate nonparametric survival and cumulative incidence with competing exits.

    Parameters
    ----------
    spec : SurvivalSpec
        Use population borrower with default alone, or facility with distinct causes from default,
        maturity, refinancing and prepayment. Supply one history per issuer (and loan ID for
        facilities), one-based entry age and consecutive quarter ordinals through first exit. Set x to
        [], known before period and available at or after period. Training stops before the first
        outcome released after as_of. A final observed non-exit counts as censored.

    Returns
    -------
    SurvivalFit
        Risk and censoring counts by age, conditional hazards, survival and cumulative incidence in
        cause order. Probabilities condition on survival to the earliest observed age. Histories with no
        released first quarter count as pending.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        An entity repeats, ages are disconnected, timing or causes are invalid, observations continue
        after exit or no quarter is resolved by the cutoff.

    Sources
    -------
    - Aalen and Johansen (1978). An Empirical Transition Matrix for Non-Homogeneous Markov Chains
      Based on Censored Observations.
      https://www.math.ku.dk/bibliotek/arkivet/preprints-fra-ims/1977/preprint_1977_-_no_6_aalen__odd__johansen__s_ren_-_an_empirical_transition_matrix_for_non-homogeneous---.pdf

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("survival_spec.schema.json"))["examples"][0]
    >>> result = econ.survival(spec)
    >>> result["at_risk"], result["censored"]
    ([6, 3], [1, 1])
    """
    ...
