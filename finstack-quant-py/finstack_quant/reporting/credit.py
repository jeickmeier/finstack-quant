"""Inspect Econ credit forecasts by quarter, exit cause and rating.

Use the same horizon to compare borrower default with default on an open loan.
Both views keep the model's decimal probabilities, ready for percentage formatting
with :func:`finstack_quant.reporting.tables.show`.

Examples:
--------
>>> import json
>>> from finstack_quant import econ
>>> from finstack_quant.reporting import credit
>>> spec = json.loads(econ.schema.get("facility_path_spec.schema.json"))["examples"][0]
>>> loan = credit.survival_path(econ.facility_path(spec))
>>> loan.loc[2, ["issuer", "facility"]].tolist()
['Juniper', 'loan-1']
>>> loan["survival"].tolist()
[0.54, 0.0, 0.0]
"""

from __future__ import annotations

from typing import TYPE_CHECKING

if TYPE_CHECKING:
    import pandas as pd

    from finstack_quant._wire.econ import FacilityPathFit, PredictMigrationFit, PredictSurvivalFit

__all__ = ["grade_transitions", "survival_path"]


def survival_path(fit: PredictSurvivalFit | FacilityPathFit) -> pd.DataFrame:
    """Label the conditional hazards and cumulative exit probabilities of a projected path.

    Parameters
    ----------
    fit : PredictSurvivalFit or FacilityPathFit
        Complete result of ``econ.predict_survival`` or ``econ.facility_path``.
        A facility projection from the former retains its fitted risk set.
        To include borrower default and contractual maturity alongside early
        loan exits, supply the joint path from the latter.

    Returns:
    -------
    pandas.DataFrame
        One row per one-based quarterly horizon, indexed by ``horizon``.
        Columns include the risk population, origin quarter ordinal ``as_of``,
        scenario, and issuer and facility IDs when supplied by the joint path.
        For each cause in model order, ``hazard_<cause>`` is conditional on
        exposure at the start of the quarter and ``incidence_<cause>`` is
        cumulative through its close. ``survival`` is the probability of
        remaining exposed at that close. All probabilities are fractions.
        The table preserves rows after payoff, including zero hazards.

    Raises:
    ------
    ModuleNotFoundError
        If pandas is unavailable.
    KeyError
        If a required projection field is missing.
    ValueError
        If a row lacks one hazard or incidence value per cause.

    Examples:
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> from finstack_quant.reporting import credit
    >>> spec = json.loads(econ.schema.get("predict_survival_spec.schema.json"))["examples"][0]
    >>> borrower = credit.survival_path(econ.predict_survival(spec))
    >>> borrower.index.tolist()
    [1, 2]
    >>> borrower.at[2, "population"]
    'borrower'
    >>> borrower["incidence_default"].map("{:.0%}".format).tolist()
    ['10%', '28%']
    """
    import pandas as pd

    causes = fit["causes"]
    curve = fit["curve"]
    frame = pd.DataFrame(
        {
            "population": fit.get("population", "facility"),
            "as_of": fit["as_of"],
            "scenario": fit["scenario"],
            "issuer": fit.get("issuer"),
            "facility": fit.get("facility"),
            "survival": [point["survival"] for point in curve],
        },
        index=pd.Index([point["quarter"] for point in curve], name="horizon"),
    )
    for field, prefix in (("hazards", "hazard"), ("incidence", "incidence")):
        for cause, *values in zip(causes, *[point[field] for point in curve], strict=True):
            frame[f"{prefix}_{cause}"] = values
    return frame


def grade_transitions(fit: PredictMigrationFit) -> pd.DataFrame:
    """Label each cumulative grade transition matrix by horizon and starting grade.

    Parameters
    ----------
    fit : PredictMigrationFit
        Complete ``econ.predict_migration`` result with its original ordered
        grades, including default last, and one square matrix per future quarter.

    Returns:
    -------
    pandas.DataFrame
        Rows indexed by one-based quarterly ``horizon`` and starting grade
        ``start``. Columns labelled ``end`` follow the same grade order. Each
        cell gives the probability as a fraction of being in the column grade
        at that horizon given the row grade at the origin. The absorbing default row is
        retained. The origin quarter ordinal and scenario are available as
        ``frame.attrs["as_of"]`` and ``frame.attrs["scenario"]``.

    Raises:
    ------
    ModuleNotFoundError
        If pandas is unavailable.
    KeyError
        If a required projection field is missing.
    ValueError
        If the transition matrices cannot be aligned with both grade axes.

    Examples:
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> from finstack_quant.reporting import credit
    >>> spec = json.loads(econ.schema.get("predict_migration_spec.schema.json"))["examples"][0]
    >>> grades = credit.grade_transitions(econ.predict_migration(spec))
    >>> grades.loc[2].columns.tolist()
    ['A', 'B', 'default']
    >>> grades.xs("B", level="start")["default"].tolist()
    [0.1, 0.28]
    """
    import numpy as np
    import pandas as pd

    labels = fit["grades"]
    steps = fit["transitions"]
    rows = pd.MultiIndex.from_product([range(1, len(steps) + 1), labels], names=["horizon", "start"])
    frame = pd.DataFrame(np.vstack(steps), index=rows, columns=pd.Index(labels, name="end"))
    frame.attrs.update(as_of=fit["as_of"], scenario=fit["scenario"])
    return frame
