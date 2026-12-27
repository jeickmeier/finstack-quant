"""Issuer forecasting, structural change and panel dynamics."""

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
        Chronological responses and design rows, minimum segment support and bootstrap settings for the
        trimmed scan.

    Returns
    -------
    BreaksFit
        Estimated change locations, segment fits and search-adjusted evidence.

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
    >>> spec = json.loads(econ.schema.get("breaks_spec.schema.json"))["examples"][0]
    >>> result = econ.breaks(spec)
    >>> bool(result)
    True
    """
    ...

def dynamic_panel(spec: DynamicPanelSpec) -> DynamicPanelFit:
    """Estimate a dynamic panel by Arellano–Bond difference GMM.

    Parameters
    ----------
    spec : DynamicPanelSpec
        Issuer and period keys, outcomes, regressors, instrument lag bounds and estimation settings. Gaps
        remain missing.

    Returns
    -------
    DynamicPanelFit
        Lag and driver slopes, instrument counts, raw sampling covariance and specification tests.
        A standard error is None if deleting one issuer removes identification of that term.
        See uncertainty_unavailable for the affected names and reasons.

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
    >>> spec = json.loads(econ.schema.get("dynamic_panel_spec.schema.json"))["examples"][0]
    >>> result = econ.dynamic_panel(spec)
    >>> bool(result)
    True
    """
    ...

def mixed_effects(spec: MixedEffectsSpec) -> MixedEffectsFit:
    """Estimate sector effects and partially pooled issuer intercepts by restricted maximum likelihood.

    Parameters
    ----------
    spec : MixedEffectsSpec
        Complete issuer observations with stable sector labels and exogenous predictors in
        consistent units. Provide repeated observations and issuer contrasts within sectors.

    Returns
    -------
    MixedEffectsFit
        Fixed slopes, squared outcome variances and shrunken issuer effects. The
        ``random.competitors`` list reports other minima within two criterion units
        that change an offset by at least 0.1 residual standard deviations.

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
    >>> spec = json.loads(econ.schema.get("mixed_effects_spec.schema.json"))["examples"][0]
    >>> result = econ.mixed_effects(spec)
    >>> bool(result)
    True
    """
    ...

def nardl(spec: NardlSpec) -> NardlFit:
    """Estimate asymmetric responses to increases and decreases in economic drivers.

    Parameters
    ----------
    spec : NardlSpec
        Ordered outcome and predictor levels with autoregressive and distributed lag orders measured in
        periods.

    Returns
    -------
    NardlFit
        Signed response paths, symmetry tests and supported long-run effects in outcome units per driver
        unit.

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
    >>> spec = json.loads(econ.schema.get("nardl_spec.schema.json"))["examples"][0]
    >>> result = econ.nardl(spec)
    >>> bool(result)
    True
    """
    ...

def predict_mixed(spec: PredictMixedSpec) -> PredictMixedFit:
    """Predict outcomes for established and unseen borrowers under partial pooling.

    Parameters
    ----------
    spec : PredictMixedSpec
        Live or serialized mixed fit, one predictor row in training order, issuer name
        and represented sector. Retain the fitted sector for a known issuer.

    Returns
    -------
    PredictMixedFit
        Population and conditional means in outcome units. An unseen issuer receives
        the population mean with a ``None`` offset.

    Raises
    ------
    TypeError
        The specification is not a dictionary or cannot be serialized.
    ValueError
        Invalid labels, sectors, dimensions or estimates. Issuer weights must agree
        with the counts and variances to the precision of the 12-digit examples.
    RuntimeError
        The calculation fails a numerical or convergence check.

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
        Result of :func:`mixed_effects`.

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
