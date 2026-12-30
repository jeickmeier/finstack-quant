"""Issuer forecasting, structural change and panel dynamics.

>>> import json
>>> from finstack_quant import econ
>>> spec = json.loads(econ.schema.get("breaks_spec.schema.json"))["examples"][0]
>>> econ.breaks(spec)["break_periods"]
[106, 112]
"""

from __future__ import annotations

from finstack_quant.core.table import ArrowTable

from finstack_quant._wire.econ import (
    BreaksFit,
    BreaksSpec,
    DynamicPanelFit,
    DynamicPanelSpec,
    MixedEffectsFit,
    MixedEffectsSpec,
    NardlFit,
    NardlSpec,
    PredictMixedFit,
    PredictMixedSpec,
)

def breaks(spec: BreaksSpec) -> BreaksFit:
    """Search a regression history for changes in fitted coefficients.

    Parameters
    ----------
    spec : BreaksSpec
        Give consecutive period ordinals, finite first-release outcomes ``y`` and one ``x`` row per
        period in ``names`` order. Omit the intercept and use empty rows for a change in mean.
        Supply nondecreasing publication days ``available`` and inclusive cutoff ``as_of``, both in
        days since 1970-01-01. Require ``min_segment`` above the coefficient count including the
        intercept, and enough visible rows for ``max_breaks + 1`` segments with at least one break
        allowed. Choose sequential false alarm probability ``alpha`` in (0, 1). Supply at least
        two Gaussian bootstrap replications and an unsigned 32-bit seed for the single-look test.

    Returns
    -------
    BreaksFit
        BIC by break count, first period of each new segment in the selected partition,
        intercept-first coefficients, CUSUM and a bootstrap p-value for the best single split. The
        separate sequential monitor reports the first alert in ``alarm``, or ``None`` if none.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Periods have gaps, releases are out of order, the cutoff leaves too few rows, a segment
        lacks rank, a partition has zero residual variance or the search exceeds its budget.
    RuntimeError
        The bootstrap F statistic cannot be represented.

    Sources
    -------
    - Bai and Perron (2003). Computation and Analysis of Multiple Structural Change Models.
      https://doi.org/10.1002/jae.659

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("breaks_spec.schema.json"))["examples"][0]
    >>> result = econ.breaks(spec)
    >>> result["break_periods"]
    [106, 112]
    """
    ...

def dynamic_panel(spec: DynamicPanelSpec) -> DynamicPanelFit:
    """Estimate a dynamic panel by Arellano–Bond difference GMM.

    Parameters
    ----------
    spec : DynamicPanelSpec
        Supply one finite level ``y`` per unique integer entity and period, in any row order.
        Flatten strictly exogenous levels ``x`` by row in ``names`` order. Exclude the constant and
        automatic ``lag_y``. Use empty names and data without controls. Gaps restart histories.
        Require ``2 <= min_lag <= max_lag`` below the row count, with a continuous history reaching
        the last lag. Contributing issuers must outnumber instruments. Level instruments collapse
        by lag. Set ``two_step`` to ``True`` for efficient weighting with Windmeijer correction or
        ``False`` for one step without correction. Use ``system_gmm`` for independent choices.

    Returns
    -------
    DynamicPanelFit
        Slopes, issuer-robust covariance, instrument counts and differenced residuals in
        entity-period order. Use ``rows`` to locate original inputs. Hansen inference requires an
        overidentified two-step fit. If deleting an issuer loses identification, affected standard
        errors are ``None`` with reasons in ``uncertainty_unavailable``.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Keys repeat, the lag window lacks support, instruments outnumber or equal contributing
        issuers, or the moment covariance or design is singular.
    RuntimeError
        The covariance, serial test or Hansen statistic overflows.

    Sources
    -------
    - Arellano and Bond (1991). Some Tests of Specification for Panel Data: Monte Carlo Evidence
      and an Application to Employment Equations.
      https://doi.org/10.2307/2297968
    - Windmeijer (2005). A finite sample correction for the variance of linear efficient two-step
      GMM estimators.
      https://doi.org/10.1016/j.jeconom.2004.02.005

    docs/REFERENCES.md#econ-panel

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("dynamic_panel_spec.schema.json"))["examples"][0]
    >>> result = econ.dynamic_panel(spec)
    >>> result["names"]
    ['lag_y', 'growth']
    """
    ...

def mixed_effects(spec: MixedEffectsSpec) -> MixedEffectsFit:
    """Estimate sector effects and partially pooled issuer intercepts by restricted maximum likelihood.

    Parameters
    ----------
    spec : MixedEffectsSpec
        Give complete rows with a nonblank issuer ID, one stable sector per issuer, finite outcome
        ``y`` and finite predictor vector ``x`` in unique ``names`` order. Omit the intercept and
        use empty names and predictors for sector means alone. Optional ``interactions`` lists
        distinct predictors with sector-specific slopes and requires multiple sectors. Omit it for
        common slopes. Include repeated observations, more issuers than sectors and more rows than
        fixed coefficients.

    Returns
    -------
    MixedEffectsFit
        Fixed coefficients in ``terms`` order, issuer and residual variances in squared outcome
        units and shrunken issuer offsets in outcome units. The ``random.competitors`` list reports
        other minima within two criterion units that change an offset by at least 0.1 residual
        standard deviations.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Sector assignments conflict, interaction labels are invalid, support or rank is
        insufficient, or the restricted likelihood minimum cannot be resolved within the search
        budget.
    RuntimeError
        The estimated variances or issuer effects overflow.

    Sources
    -------
    - Bates, Mächler, Bolker and Walker (2015). Fitting Linear Mixed-Effects Models Using lme4.
      https://doi.org/10.18637/jss.v067.i01

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("mixed_effects_spec.schema.json"))["examples"][0]
    >>> result = econ.mixed_effects(spec)
    >>> result["terms"]
    ['intercept']
    """
    ...

def nardl(spec: NardlSpec) -> NardlFit:
    """Estimate asymmetric responses to increases and decreases in economic drivers.

    Parameters
    ----------
    spec : NardlSpec
        Use consecutive fiscal quarter ordinals in ``periods`` (Q1 divisible by four). Supply one
        outcome ``y`` per quarter, using ``None`` before release. Missing outcomes exclude affected
        lags without closing gaps. Supply complete finite driver levels in rows of ``x`` in
        ``dynamics.names`` order, with both increases and decreases. Set ``dynamics.orders`` to
        unique pairs of nonnegative lag counts ``p`` (outcomes) and ``q`` (last driver lag, zero
        for current only). Optional ``dynamics.seasonal`` adds quarterly indicators, off by default.
        Set ``horizon`` in quarters, zero for impact only. The first supplied quarter anchors the
        signed sums and sample window. To change the window, slice the histories before calling
        ``nardl``. It ignores ``dynamics.start``.

    Returns
    -------
    NardlFit
        Stable equation selected by BIC and signed responses to permanent +1 and −1 steps per
        driver, from impact through the horizon in outcome units. Symmetry tests condition on the
        selected order. Check driver warnings for unavailable tests or long-run effects.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        The calendar has gaps, drivers are incomplete, no outcome has been released, no stable
        identified lag order fits or the requested path is too large.
    RuntimeError
        Accumulating signed changes or propagating the response path overflows.

    Sources
    -------
    - Shin, Yu and Greenwood-Nimmo (2014). Modelling Asymmetric Cointegration and Dynamic
      Multipliers in a Nonlinear ARDL Framework.
      https://doi.org/10.1007/978-1-4899-8008-3_9

    docs/REFERENCES.md#econ-forecast

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("nardl_spec.schema.json"))["examples"][0]
    >>> result = econ.nardl(spec)
    >>> result["responses"][0]["name"]
    'cost'
    """
    ...

def predict_mixed(spec: PredictMixedSpec) -> PredictMixedFit:
    """Predict outcomes for established and unseen borrowers under partial pooling.

    Parameters
    ----------
    spec : PredictMixedSpec
        Pass the complete ``mixed_effects`` result as ``fit``, preserving its coefficient order and
        issuer effects. Match the training ``names`` exactly and supply one finite predictor vector
        ``x`` in that order and units without intercept or interactions. Give a nonblank issuer ID
        and a represented sector. A known issuer must retain its fitted sector.

    Returns
    -------
    PredictMixedFit
        Population and conditional means in outcome units. For a known issuer, ``offset`` is the
        fitted adjustment, possibly zero. For an unseen issuer it is ``None`` and both means
        coincide.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Labels, sectors, dimensions or fitted values are invalid. Issuer weights must agree with
        counts and variances to the precision of the 12-digit examples.
    RuntimeError
        The fixed prediction or its sum with the issuer offset overflows.

    Sources
    -------
    - Bates, Mächler, Bolker and Walker (2015). Fitting Linear Mixed-Effects Models Using lme4.
      https://doi.org/10.18637/jss.v067.i01

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("predict_mixed_spec.schema.json"))["examples"][0]
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.predict_mixed(spec)["mean"], 2.25, atol=1e-10, rtol=0)
    >>> spec["issuer"] = "new"
    >>> econ.predict_mixed(spec)["offset"] is None
    True
    """
    ...

def mixed_effects_table(fit: MixedEffectsFit) -> ArrowTable:
    """Tabulate the issuer effects of a mixed-effects fit.

    Parameters
    ----------
    fit : MixedEffectsFit
        Complete result of :func:`mixed_effects`. The issuer counts, shrinkage weights and
        offsets come from ``fit["random"]["effects"]`` in training issuer order.

    Returns
    -------
    ArrowTable
        One row per training issuer in lexical order. Columns ``issuer``,
        ``sector``, ``count`` (retained observations), ``weight`` (shrinkage
        weight on the issuer's mean residual; zero is complete pooling) and
        ``offset`` (conditional intercept adjustment, outcome units).

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``MixedEffectsFit`` schema.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> fit = json.loads(econ.schema.get("mixed_effects_fit.schema.json"))["examples"][0]
    >>> table = econ.mixed_effects_table(fit).to_pandas()
    >>> list(table.columns) == ["issuer", "sector", "count", "weight", "offset"]
    True
    >>> len(table) == len(fit["random"]["effects"])
    True
    """
    ...
