"""Fit regression and panel models from schema records.

>>> from finstack_quant import econ
>>> econ.autocovariances({"values": [1.0, 2.0, 3.0], "max_lag": 1, "standardized": True})["mean"]
2.0
"""

from __future__ import annotations
from finstack_quant._wire.econ import (
    AdoptionFit,
    AdoptionSpec,
    AndersonRubinSetFit,
    AndersonRubinSetSpec,
    AttentionFit,
    AttentionLogitFit,
    AttentionLogitSpec,
    AttentionSpec,
    AutocovarianceFit,
    AutocovarianceSpec,
    BaconFit,
    BaconSpec,
    BinscatterFit,
    BinscatterSpec,
    CensoredFit,
    CensoredSpec,
    ChoiceFit,
    ChoiceSpec,
    ComparisonFit,
    ComparisonSpec,
    CountFit,
    CountSpec,
    DensityFit,
    DensityJumpFit,
    DensityJumpSpec,
    DensitySpec,
    DiagnosticFit,
    DiagnosticSpec,
    DiscontinuityFit,
    DiscontinuitySpec,
    GoodnessFit,
    GoodnessSpec,
    HeckmanFit,
    HeckmanSpec,
    KClassFit,
    KClassSpec,
    LocalSmoothFit,
    LocalSmoothSpec,
    ModelSearchFit,
    ModelSearchSpec,
    NormalityFit,
    NormalitySpec,
    PanelArdlFit,
    PanelArdlSpec,
    PanelChoiceFit,
    PanelChoiceSpec,
    PanelErrorsFit,
    PanelErrorsSpec,
    PanelIvFit,
    PanelIvSpec,
    PanelTestFit,
    PanelTestSpec,
    PenaltyPathFit,
    PenaltyPathSpec,
    QuantileInferenceFit,
    QuantileInferenceSpec,
    ResistantFit,
    ResistantSpec,
    SandwichFit,
    SandwichSpec,
    SplineFit,
    SplineSpec,
    StaticPanelFit,
    StaticPanelSpec,
    SystemFit,
    SystemGmmFit,
    SystemGmmSpec,
    SystemSpec,
)

def adoption(spec: AdoptionSpec) -> AdoptionFit:
    """Estimate an event-time path for staggered adoption or reversible exposure.

    Parameters
    ----------
    spec : AdoptionSpec
        Supply panel with integer entities and consecutive periods on a balanced grid and level strictly
        between zero and one, finite outcomes and boolean treated in input order starting untreated. Give
        increasing signed horizons omitting -1. Use group_time (optional not_yet and varying_base, both false
        by default), sun_abraham with never-treated comparisons, dynamic_twfe (other dates pooled into
        reference), imputation (leads fitted separately on untreated rows), switching for stable switches, or
        lp_did with projection. Optional rectangular covariates apply except for switching and sun_abraham.
        For projection give rule absorbing, reversible or one_off, positive stabilization and baseline
        lengths, first_only and balanced flags, nonnegative outcome_lags and difference_lags and either
        optional fixed row propensity strictly between zero and one or rectangular entry_covariates for a
        logit on each retained risk set. Optional unsigned seed requests cluster multiplier bands (draws
        default 999). Optional sensitivity uses nonnegative relative multiple and smoothness in outcome units
        on a full grid with a -2 lead and single fixed baseline.

    Returns
    -------
    AdoptionFit
        Effects, retained input rows for local contrasts, cluster counts and covariance, equal-horizon pooled
        post effect, pretrend test, optional bands and conservative sensitivity intervals in outcome units.
        Missing support or insufficient clusters can withhold inference.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("adoption_spec.schema.json"))["examples"][0]
    >>> "pooled" in econ.adoption(spec)
    True
    """
    ...

def anderson_rubin_set(spec: AndersonRubinSetSpec) -> AndersonRubinSetFit:
    """Invert a scalar Anderson–Rubin test on a finite grid or analytically under classical covariance.

    Parameters
    ----------
    spec : AndersonRubinSetSpec
        Supply finite outcome y and treatment vectors and flat row-major controls and instruments matching
        model labels. Set model.level to fractional coverage between zero and one. Use classical or hc1 for
        cross sections, or cr0 or cr1 with panel identifiers and no intercept. Supply a strictly increasing
        finite grid of candidate slopes or omit it for classical analytic inversion.

    Returns
    -------
    AndersonRubinSetFit
        Accepted components in outcome units per treatment unit, retained row numbers and candidate tests.
        Missing endpoints denote proven infinite tails. Truncated components stop at a grid boundary. Grid
        runs describe only the tested points.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("anderson_rubin_set_spec.schema.json"))["examples"][0]
    >>> "accepted" in econ.anderson_rubin_set(spec)
    True
    """
    ...

def attention(spec: AttentionSpec) -> AttentionFit:
    """Solve finite rational inattention with Shannon costs and optional menu deletion.

    Parameters
    ----------
    spec : AttentionSpec
        Supply distinct choices, positive state prior summing to one and a state-by-choice values matrix in
        utility units. Give exactly one positive price in utility per nat or interior capacity in nats.
        Optional omit names one choice to remove for a second solution under the same constraint.

    Returns
    -------
    AttentionFit
        Baseline policy with state probabilities, marginal shares, active choices, fixed-point diagnostics,
        price, information in nats and expected utility. Optional changed policy and largest absolute
        log-odds shift for jointly active alternatives quantify departures from IIA.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("attention_spec.schema.json"))["examples"][0]
    >>> "policy" in econ.attention(spec)
    True
    """
    ...

def attention_logit(spec: AttentionLogitSpec) -> AttentionLogitFit:
    """Estimate common linear utility slopes for rational inattention across environments.

    Parameters
    ----------
    spec : AttentionLogitSpec
        Supply distinct slope names, finite initial coefficients with observed choices active, fixed positive
        price in utility per nat and nonempty environments. Each environment has ordered choices, a positive
        normalized state prior, state-by-choice-by-slope x and state-by-choice nonnegative integer counts.
        Environments solve separate policies at common slopes.

    Returns
    -------
    AttentionLogitFit
        Maximum-likelihood coefficients, local observed-information standard errors, log likelihood,
        iterations and one policy per environment in input order. Price fixes the utility scale.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("attention_logit_spec.schema.json"))["examples"][0]
    >>> "coefficients" in econ.attention_logit(spec)
    True
    """
    ...

def autocovariances(spec: AutocovarianceSpec) -> AutocovarianceFit:
    """Estimate consecutive autocovariances and their observation-level influence contributions.

    Parameters
    ----------
    spec : AutocovarianceSpec
        Supply at least two finite values ordered from oldest to newest, max_lag from zero to one less than
        sample size and standardized. Set standardized to true to divide every lag by the nonzero sample
        variance.

    Returns
    -------
    AutocovarianceFit
        Mean in input units, values from lag zero through max_lag using the full sample divisor, and an
        observation-by-lag influence matrix. Values and influences are in squared input units for raw
        estimates or unitless for standardized estimates.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("autocovariance_spec.schema.json"))["examples"][0]
    >>> "values" in econ.autocovariances(spec)
    True
    """
    ...

def bacon(spec: BaconSpec) -> BaconFit:
    """Decompose the static two-way fixed effect into weighted two-by-two differences.

    Parameters
    ----------
    spec : BaconSpec
        Supply panel with aligned integer entities and consecutive periods on a balanced calendar and level
        in (0,1), finite outcomes and absorbing boolean treated in row order. Each unit starts untreated and
        at least two exposure timings including never exposed must occur.

    Returns
    -------
    BaconFit
        Static effect in outcome units, pair contrasts and shares and signed observation weights for treated
        rows, including total negative weight.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("bacon_spec.schema.json"))["examples"][0]
    >>> "effect" in econ.bacon(spec)
    True
    """
    ...

def binscatter(spec: BinscatterSpec) -> BinscatterFit:
    """Bin two series after optional controls and one-way fixed-effect adjustment.

    Parameters
    ----------
    spec : BinscatterSpec
        Supply finite aligned x and y arrays, bins between one and sample size, optional controls as a finite
        row matrix without a constant and optional groups as one integer group code per row. Equal x values
        stay together. Adjusted axes retain the original means.

    Returns
    -------
    BinscatterFit
        Mean x and y per occupied bin in increasing adjusted x order, observations per bin and zero-based bin
        membership in original row order.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("binscatter_spec.schema.json"))["examples"][0]
    >>> "x" in econ.binscatter(spec)
    True
    """
    ...

def censored(spec: CensoredSpec) -> CensoredFit:
    """Fit a censored location-scale model or a truncated normal regression.

    Parameters
    ----------
    spec : CensoredSpec
        Supply finite observations y, one row of x per observation and slope names. An intercept is
        automatic. Set lower or upper or both in outcome units. Values at a limit represent censoring under
        normal, logistic or extreme_value (minimum type I) errors. Use truncated_normal for a sample drawn
        strictly inside the limits.

    Returns
    -------
    CensoredFit
        Latent coefficients, error scale, observed-information coefficient covariance, log likelihood, fitted
        means and average McDonald–Moffitt derivatives in slope order. Truncated means condition on
        inclusion.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("censored_spec.schema.json"))["examples"][0]
    >>> "left_censored" in econ.censored(spec)
    True
    """
    ...

def choice(spec: ChoiceSpec) -> ChoiceFit:
    """Fit a pooled binary, ordered or multinomial response and calculate continuous marginal effects.

    Parameters
    ----------
    spec : ChoiceSpec
        Supply model binary_logit, binary_probit, ordered_logit, ordered_probit or multinomial_logit,
        predictor names excluding a constant, finite complete rows x, zero-based responses y and distinct
        categories in code order. All categories must occur. Binary code 1 is the event and multinomial code
        0 is the reference. Ordered models fit increasing cuts without a constant. Set effects to average
        (default), means or an object with profile in original predictor units. Optional binary threshold
        lies strictly between zero and one and defaults to 0.5. Set brant true for ordered logit slopes or
        omit to a multinomial category code for a Hausman–McFadden test.

    Returns
    -------
    ChoiceFit
        Original-unit coefficients and inverse Fisher covariance for independent choices, row probabilities
        and index scores, classification and confusion counts, slope odds ratios for binary or ordered logit,
        and category-by-predictor probability derivatives per predictor unit with conditional delta standard
        errors. Requested diagnostics report unavailable inference for indefinite or singular covariance
        differences.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("choice_spec.schema.json"))["examples"][0]
    >>> "coefficients" in econ.choice(spec)
    True
    """
    ...

def compare_groups(spec: ComparisonSpec) -> ComparisonFit:
    """Test differences in location or scale, or association between paired observations.

    Parameters
    ----------
    spec : ComparisonSpec
        Supply finite groups as an array of samples. Choose method one_sample_t, paired_t, pooled_t, welch_t,
        anova, welch_anova, mann_whitney, wilcoxon, kruskal_wallis, van_der_waerden, median, variance_ratio,
        bartlett, levene, brown_forsythe, siegel_tukey, pearson, spearman or kendall. Pair observations by
        position for paired_t, two-group wilcoxon and correlations. Use one or two samples for wilcoxon, two
        for independent comparisons and at least two for omnibus tests. The t tests and wilcoxon accept a
        null mean or location difference in sample units (default zero). Alternative defaults to two_sided,
        with less and greater available for non-omnibus tests. Central intervals use level in (0,1), default
        0.95. Median ties count below by default, or set median_ties to above or discard.

    Returns
    -------
    ComparisonFit
        Test statistic, reference law, applicable degrees of freedom, p-value and original group sizes. Mean
        tests and Pearson (n > 3) give central confidence bounds. Rank tests report tied block sizes and
        discarded zeros. Exact tails apply to untied rank sums and nonzero signed ranks up to 50 observations
        and untied Kendall up to 30 pairs. Larger or tied samples use normal approximations with a half-unit
        correction for rank sums and signed ranks. Spearman uses a t approximation.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("comparison_spec.schema.json"))["examples"][0]
    >>> "group_sizes" in econ.compare_groups(spec)
    True
    """
    ...

def count_regression(spec: CountSpec) -> CountFit:
    """Estimate a log-link Poisson quasi-likelihood or NB2 count regression.

    Parameters
    ----------
    spec : CountSpec
        Supply nonnegative integral counts y, a matching matrix x and slope names. The intercept is
        automatic. Select poisson or nb2 in model. Optional per-row log offsets (offset) and positive
        exposures (exposure) default to zero and one respectively. When both are present the offset and
        natural log exposure add.

    Returns
    -------
    CountFit
        Coefficients, rate ratios and average count derivatives in slope order, fitted counts, robust and
        model covariance, log likelihood and a one-sided overdispersion test. NB2 reports quadratic variance
        coefficient alpha.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("count_spec.schema.json"))["examples"][0]
    >>> "coefficients" in econ.count_regression(spec)
    True
    """
    ...

def density(spec: DensitySpec) -> DensityFit:
    """Estimate a univariate kernel density on a supplied grid.

    Parameters
    ----------
    spec : DensitySpec
        Supply nonempty finite x and grid arrays in common units, kernel gaussian, epanechnikov, triangular
        or uniform, and bandwidth as {fixed: h} for positive standard deviation h or silverman or
        sheather_jones for automatic selection on nonconstant data. The latter uses Gaussian direct plug-in
        pilots.

    Returns
    -------
    DensityFit
        Density per x unit in grid order, actual bandwidth, kernel and observation count.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("density_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.density(spec)
    True
    """
    ...

def density_jump(spec: DensityJumpSpec) -> DensityJumpFit:
    """Screen for a discontinuity in the running-variable density separately from treatment effects.

    Parameters
    ----------
    spec : DensityJumpSpec
        Supply finite score observations, cutoff, positive bandwidth in score units, polynomial degree one or
        two and kernel triangular, uniform or epanechnikov. Each side must support every leave-one-out
        empirical CDF slope. Cutoff ties enter the right side.

    Returns
    -------
    DensityJumpFit
        One-sided densities and right-minus-left difference per score unit with delete-one jackknife standard
        error and two-sided normal probability when defined.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("density_jump_spec.schema.json"))["examples"][0]
    >>> "left" in econ.density_jump(spec)
    True
    """
    ...

def discontinuity(spec: DiscontinuitySpec) -> DiscontinuityFit:
    """Estimate sharp or fuzzy cutoff effects with local linear or quadratic bias correction.

    Parameters
    ----------
    spec : DiscontinuitySpec
        Supply finite aligned score, y and optional treatment arrays, a finite cutoff, degree one or two,
        kernel triangular, uniform or epanechnikov and fractional level in (0, 1). Optional positive
        bandwidth and bias_bandwidth are half widths in score units. Omitted widths use plug-in squared-error
        selection on observed support. Ties enter the right side.

    Returns
    -------
    DiscontinuityFit
        Conventional and robust bias-corrected effects, HC0 standard errors, intervals, effective rows,
        bandwidths and pilot settings. Fuzzy results linearize the effect ratio.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("discontinuity_spec.schema.json"))["examples"][0]
    >>> "degree" in econ.discontinuity(spec)
    True
    """
    ...

def goodness_of_fit(spec: GoodnessSpec) -> GoodnessFit:
    """Calibrate empirical distribution tests against a fixed or re-estimated continuous null by simulation.

    Parameters
    ----------
    spec : GoodnessSpec
        Supply at least three finite values in sample, test (anderson_darling, kolmogorov_smirnov,
        cramer_von_mises, watson or lilliefors), distribution, positive simulations and unsigned 32-bit seed.
        For a specified null supply parameters in sample units as [location, scale] for normal, logistic or
        gumbel (maxima), [mean] for exponential, [shape, scale] for gamma or weibull, or [df] for
        chi_squared. Only locations may be nonpositive. Positive-support families require strictly positive
        observations. Omit parameters for moment fitting on the sample and every replicate. Lilliefors
        requires fitted normal (sample standard deviation) or exponential.

    Returns
    -------
    GoodnessFit
        Sample size, test, distribution, fitted flag and parameters in input order, dimensionless statistic,
        plus-one Monte Carlo upper-tail probability, exceedances, simulations and seed. Simulation error
        depends on replicate count.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("goodness_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.goodness_of_fit(spec)
    True
    """
    ...

def heckman(spec: HeckmanSpec) -> HeckmanFit:
    """Estimate a normal sample-selection model with correlated outcome and selection errors.

    Parameters
    ----------
    spec : HeckmanSpec
        Set method to two_step for corrected two-step estimation or joint for full likelihood. Supply y with
        null for each unobserved outcome, finite outcome regressors x and probit regressors selection on all
        rows, and slope names names and selection_names. Both equations include an automatic intercept.
        Include selected and unselected cases and identify the selection correction separately from outcome
        slopes.

    Returns
    -------
    HeckmanFit
        Outcome and probit coefficients with covariance matrices, outcome error scale, error correlation and
        number of observed outcomes. Two-step outcome covariance includes first-stage uncertainty.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("heckman_spec.schema.json"))["examples"][0]
    >>> "selected" in econ.heckman(spec)
    True
    """
    ...

def k_class(spec: KClassSpec) -> KClassFit:
    """Estimate a structural equation with one or more endogenous regressors by k-class instrumental variables.

    Parameters
    ----------
    spec : KClassSpec
        Supply finite outcomes y and flat row-major controls, treatments and excluded instruments with
        distinct control_names, treatment_names and instrument_names. Set intercept explicitly. Use method
        fixed with finite kappa (0 for OLS, 1 for 2SLS), liml or fuller with positive alpha. Covariance is
        classical or hc1 without clusters, or cr0 or cr1 with an integer cluster per row. Include at least
        one excluded instrument per treatment and positive residual degrees of freedom.

    Returns
    -------
    KClassFit
        Structural coefficients in intercept, control and treatment order, covariance based on structural
        residuals holding kappa fixed, estimated kappa, ranks, partial strength and joint first-stage tests.
        Cragg–Donald and Sargan diagnostics require independent homoskedastic errors.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("k_class_spec.schema.json"))["examples"][0]
    >>> "coefficients" in econ.k_class(spec)
    True
    """
    ...

def local_smooth(spec: LocalSmoothSpec) -> LocalSmoothFit:
    """Fit local polynomials or robust LOWESS at supplied points.

    Parameters
    ----------
    spec : LocalSmoothSpec
        Supply aligned finite x and y arrays and a nonempty grid in x units. Set method to {polynomial:
        {degree, kernel, bandwidths}} with degree zero through three and positive candidate radii in x units.
        Use gaussian (standard deviation), triangular, uniform or epanechnikov. Multiple candidates request
        leave-one-out selection. For robust LOWESS use {lowess: {span, iterations}} with fraction in (0, 1]
        and a nonnegative count of reweighting passes.

    Returns
    -------
    LocalSmoothFit
        Estimated y values and effective positive-weight counts in grid order, with polynomial bandwidth and
        optional cross-validation scores.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("local_smooth_spec.schema.json"))["examples"][0]
    >>> "fitted" in econ.local_smooth(spec)
    True
    """
    ...

def model_search(spec: ModelSearchSpec) -> ModelSearchFit:
    """Select a named least-squares model and report variance inflation and deletion diagnostics.

    Parameters
    ----------
    spec : ModelSearchSpec
        Supply finite row-major x and aligned y, linear settings including slope names, intercept, covariance
        and level, and method fixed, forward, backward, bidirectional, best_subset or general_to_specific
        with a cutoff probability. Forced slope names default to none. Through-origin searches need a forced
        slope. Set omit_aliases to true for pivoted omission of dependent optional columns (default strict).
        The Gaussian criterion is bic by default, or aic, hqic or ebic with gamma in [0,1].

    Returns
    -------
    ModelSearchFit
        Selected linear fit, evaluated terms and acceptance history, retained forced terms, omitted aliases,
        slope VIFs, deleted residuals in outcome units and studentized influence measures. Undefined deletion
        quantities are null. Intervals after selection are unadjusted for search.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("model_search_spec.schema.json"))["examples"][0]
    >>> "fit" in econ.model_search(spec)
    True
    """
    ...

def normality(spec: NormalitySpec) -> NormalityFit:
    """Diagnose univariate or joint normality with moment and characteristic-function tests.

    Parameters
    ----------
    spec : NormalitySpec
        Supply rows of finite, aligned observations, with at least eight rows, fewer variables than rows and
        nonsingular sample correlation. Each inner array contains one observation in variable order.

    Returns
    -------
    NormalityFit
        Sample size, marginal Jarque-Bera tests in column order and joint Jarque-Bera, Doornik-Hansen, Mardia
        skewness and kurtosis and Henze-Zirkler tests. Statistics and asymptotic p-values use population
        divisors and symmetric whitening for joint moment tests.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("normality_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.normality(spec)
    True
    """
    ...

def panel_ardl(spec: PanelArdlSpec) -> PanelArdlFit:
    """Fit a panel autoregressive distributed lag model in error correction form.

    Parameters
    ----------
    spec : PanelArdlSpec
        Supply distinct driver names and complete finite rows of entity and period integer keys, outcome y
        and driver vector x in name order. Use at least two entities with full-rank unit fits. Integer period
        gaps break lag windows. Set order.p >= 1 and order.q >= 0, trend to none, constant or linear and
        method to mg, pmg or dfe. PMG uses max_iter (default 200) and relative slope tolerance (default
        1e-8).

    Returns
    -------
    PanelArdlFit
        Unit adjustments and short-run terms, long-run outcome per driver unit, covariance, likelihood and
        convergence diagnostics. Unidentified mean group ratios, nonconverged inference and invalid Hausman
        comparisons are omitted or null with warnings.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("panel_ardl_spec.schema.json"))["examples"][0]
    >>> "long_run" in econ.panel_ardl(spec)
    True
    """
    ...

def panel_choice(spec: PanelChoiceSpec) -> PanelChoiceFit:
    """Fit a binary pooled, Gaussian random-intercept, Mundlak or conditional panel likelihood.

    Parameters
    ----------
    spec : PanelChoiceSpec
        Supply names and observation-by-predictor x without an intercept, binary y, aligned integer entities
        and periods with unique pairs, link logit or probit, and model pooled, random, correlated or
        conditional. Conditional logit drops constant-outcome entities and omits the intercept. Correlated
        adds entity means of all predictors. Set quadrature to 5, 7, 10, 15 or 20 nodes for random and
        correlated models only (default 20).

    Returns
    -------
    PanelChoiceFit
        Coefficient names, estimates and observed-information standard errors, log likelihood, iterations,
        retained row indices, excluded entity IDs and optional latent Gaussian scale. Population
        probabilities follow input order. Mean probability derivatives per predictor unit hold entity means
        fixed and include delta-method errors. Conditioning omits probabilities and effects.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("panel_choice_spec.schema.json"))["examples"][0]
    >>> "dropped_entities" in econ.panel_choice(spec)
    True
    """
    ...

def panel_errors(spec: PanelErrorsSpec) -> PanelErrorsFit:
    """Estimate panel coefficients with Driscoll–Kraay or panel-corrected standard errors.

    Parameters
    ----------
    spec : PanelErrorsSpec
        Supply finite outcomes y and flat row-major x with one column per name in names. Panel entities and
        integer periods must identify unique rows. For within fits set intercept false and optionally enable
        panel time_effects. Pooled fits may include an intercept and a one-step Prais–Winsten correction with
        ar set to common or individual. Use none for no AR correction. Choose covariance pairwise or casewise
        with at least two common dates per estimated moment, or driscoll_kraay with an integer bandwidth
        below the number of dates and a bartlett, parzen, tukey_hanning or quadratic_spectral
        kernel. Positive b sets scale b + 1. Quadratic spectral uses all pairs at positive bandwidth.

    Returns
    -------
    PanelErrorsFit
        Coefficients in outcome units per predictor unit, sampling covariance and standard errors,
        transformed residuals, retained source rows, lag or overlap counts and any estimated AR coefficients.
        Inference is conditional on the AR estimates.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("panel_errors_spec.schema.json"))["examples"][0]
    >>> "coefficients" in econ.panel_errors(spec)
    True
    """
    ...

def panel_iv(spec: PanelIvSpec) -> PanelIvFit:
    """Fit first-difference, error-components or Hausman–Taylor panel 2SLS.

    Parameters
    ----------
    spec : PanelIvSpec
        Supply finite y and flat row-major x and z matrices labelled by names and instruments. Name the
        endogenous and time-invariant regressors in endogenous and invariant. Use unique entity and integer
        period keys without time effects. Set method to first_difference with no intercept, invariant columns
        or variance ratio, error_components with excluded instruments, or hausman_taylor with empty z and
        instruments. For level models variance_ratio is the nonnegative random-intercept variance divided by
        idiosyncratic variance, estimated by residual moments when absent.

    Returns
    -------
    PanelIvFit
        Structural coefficients in named order, entity-clustered CR1 covariance, transformed residuals and
        original source rows. Returns exact pair support and any estimated variance ratio and quasi-demeaning
        factors. Each difference is indexed by its later row.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("panel_iv_spec.schema.json"))["examples"][0]
    >>> "coefficients" in econ.panel_iv(spec)
    True
    """
    ...

def panel_test(spec: PanelTestSpec) -> PanelTestFit:
    """Test entity effects, slope consistency, serial dependence or unequal unit variances in a static panel.

    Parameters
    ----------
    spec : PanelTestSpec
        Supply data with distinct slope names, finite row-major x without a constant, aligned y, entity codes
        and ordinal periods with unique integer pairs. Choose method fixed_f, random_lm, hausman (common
        within variance), wooldridge_ar (consecutive triples, entity CR1) or modified_wald (mean squared
        within residuals).

    Returns
    -------
    PanelTestFit
        Test statistic, reference law, degrees of freedom, upper-tail probability and original source rows.
        Singular comparisons and insufficient samples raise a validation error.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("panel_test_spec.schema.json"))["examples"][0]
    >>> "statistic" in econ.panel_test(spec)
    True
    """
    ...

def penalty_path(spec: PenaltyPathSpec) -> PenaltyPathFit:
    """Tune a Gaussian elastic-net path with optional adaptive penalties and post-selection OLS.

    Parameters
    ----------
    spec : PenaltyPathSpec
        Supply data as a penalized specification with aligned release rows, named observation-major
        predictors, outcome vector, alpha from zero (ridge) to one (lasso), descending positive lambdas and
        optional mean imputation. Use ordered validation origins or integer fold_ids per row for exchangeable
        refit rows. Optional adaptive settings give a positive ridge pilot lambda, exponent gamma and minimum
        absolute standardized pilot slope floor. Without a criterion minimize equal-fold MSE or give one
        fixed penalty. Alternatively select by aic, bic, hqic or ebic with gamma in [0,1] using active
        parameter counts. Set post_ols to true for a classical refit at 95 percent coverage (default false).

    Returns
    -------
    PenaltyPathFit
        Path, selected model and splits, sorted fold labels, adaptive L1 factors and information scores when
        requested. Slopes use original predictor units. Post-selection OLS intervals are unadjusted for
        tuning or selection.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("penalty_path_spec.schema.json"))["examples"][0]
    >>> "fit" in econ.penalty_path(spec)
    True
    """
    ...

def quantile_inference(spec: QuantileInferenceSpec) -> QuantileInferenceFit:
    """Fit multiple linear quantiles with analytic or pairs-bootstrap inference.

    Parameters
    ----------
    spec : QuantileInferenceSpec
        Supply finite y and flat row-major x with one column per unique slope name in names, intercept flag
        and strictly increasing quantiles in (0,1). Set solver.kind to interior_point (exact order statistics
        for intercept-only models) or irls with positive max_iterations and relative tolerance in (0,1). Set
        inference.kind to hall_sheather for iid residual sparsity with the 95% rule, powell with positive
        Gaussian bandwidth in response units, or pairs with settings containing seed, replications (at least
        two), level in (0,1) and optional row-aligned cluster IDs.

    Returns
    -------
    QuantileInferenceFit
        Quantile-major coefficients (constant first), fitted responses, residuals, summed check losses,
        iteration counts, objective gap bounds and solver feasibility diagnostics. Analytic inference
        includes bandwidths, covariance matrices and coefficient standard errors. Pairs inference reports
        flattened quantile-major bootstrap summaries, including failed draws.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("quantile_inference_spec.schema.json"))["examples"][0]
    >>> "coefficients" in econ.quantile_inference(spec)
    True
    """
    ...

def regression_diagnostic(spec: DiagnosticSpec) -> DiagnosticFit:
    """Test consecutive residuals or fit aligned mean or volatility equations and diagnose their innovations.

    Parameters
    ----------
    spec : DiagnosticSpec
        Supply finite chronological y, test and optional x (row-major regressors excluding an automatic
        intercept) or volatility (GARCH settings). Omit both for residuals. reset requires x and order
        (highest fitted power, at least two). likelihood_ratio and score require x and additions (aligned
        extra columns). white, breusch_pagan, glejser, harvey and breusch_godfrey require x. Supply positive
        lag order for breusch_godfrey, arch, box_pierce and ljung_box, with optional fit_df (default zero)
        for the last three. bds needs order (embedding dimension at least two) and positive epsilon in
        innovation units. durbin_watson and sign_bias take no options. Supply standardized innovations for
        sign_bias.

    Returns
    -------
    DiagnosticFit
        Test, effective row count, dimensionless statistic, law, applicable degrees of freedom and nominal
        p-value. Durbin-Watson is descriptive. Fitted degrees reduce portmanteau degrees or the ARCH
        multiplier.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("diagnostic_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.regression_diagnostic(spec)
    True
    """
    ...

def resistant(spec: ResistantSpec) -> ResistantFit:
    """Fit robust regression with empirical score sandwich uncertainty.

    Parameters
    ----------
    spec : ResistantSpec
        Supply finite y and flat row-major x with one column per unique slope name in names, intercept flag,
        positive max_iterations per refinement and relative tolerance in (0,1). Set method.kind to huber
        (cutoff 1.345), bisquare (4.685), fast_s or mm. For fast_s and mm provide a nonnegative 32-bit seed
        and positive starts for elemental subsamples, with more than twice as many observations as
        coefficients. S uses the normalized bisquare at 1.54764 and target 0.5. MM retains that scale while
        refining at 4.685.

    Returns
    -------
    ResistantFit
        Coefficients in design order (constant first), scale in response units, fitted responses, residuals,
        final weights, refinement counts, covariance and standard errors. Sandwich errors assume independent
        observations with conditionally symmetric errors and a regular score derivative.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("resistant_spec.schema.json"))["examples"][0]
    >>> "coefficients" in econ.resistant(spec)
    True
    """
    ...

def sandwich(spec: SandwichSpec) -> SandwichFit:
    """Estimate multiway cluster or Conley spatial and space-time covariance for least squares.

    Parameters
    ----------
    spec : SandwichSpec
        Supply regression with finite design rows x, outcomes y, slope names, intercept flag and optional
        inverse-variance weights. For clustering, supply groups as one string vector per dimension and
        optionally adjust each intersection by CR1 (default false). Otherwise supply conley with coordinates
        in row order, metric euclidean in cutoff units or haversine for latitude and longitude in degrees
        with cutoff in km, positive cutoff and bartlett (false for uniform inclusive). Optional integer
        periods and max_lag together add a Bartlett time taper. Set project to true to truncate negative
        eigenvalues instead of rejecting indefinite estimates.

    Returns
    -------
    SandwichFit
        Coefficient labels, estimates, covariance and standard errors in original units, counts by increasing
        cluster intersection mask and number of clipped eigenvalues.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("sandwich_spec.schema.json"))["examples"][0]
    >>> "covariance" in econ.sandwich(spec)
    True
    """
    ...

def spline(spec: SplineSpec) -> SplineFit:
    """Fit a clamped B-spline with optional linear controls and smoothing penalty.

    Parameters
    ----------
    spec : SplineSpec
        Supply aligned finite x and y arrays, a grid within the x range, degree one through five and strictly
        increasing interior knots in x units. Use penalty none, {ridge: lambda} or {roughness: lambda} with
        positive lambda on squared coefficients or squared second differences. Optional controls and
        grid_controls are matched row matrices with equal widths and no constant.

    Returns
    -------
    SplineFit
        Predictor grid, fitted responses, basis rows and coefficients in increasing basis order followed by
        control coefficients.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("spline_spec.schema.json"))["examples"][0]
    >>> "fitted" in econ.spline(spec)
    True
    """
    ...

def static_panel(spec: StaticPanelSpec) -> StaticPanelFit:
    """Estimate a static panel regression by transformation or categorical absorption.

    Parameters
    ----------
    spec : StaticPanelSpec
        Supply data with distinct slope names, finite row-major x excluding a constant, aligned y, integer
        entities and ordinal periods with unique pairs. Choose method between (equal entity weights),
        first_difference (adjacent dates only), random (Swamy–Arora GLS), mundlak (add means of varying
        slopes) or absorb (supply effects as one or more categorical code vectors, each aligned with y,
        including every desired effect). Omit effects otherwise. Set level strictly between zero and one.
        Optional covariance defaults to classical and allows entity or two-way entity-period CR0 or CR1
        except two-way for between.

    Returns
    -------
    StaticPanelFit
        Linear fit with transformed residuals, original source rows per estimate row and applicable variance
        components or absorption diagnostics. First differences and absorbed regressions omit a constant.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("static_panel_spec.schema.json"))["examples"][0]
    >>> "fit" in econ.static_panel(spec)
    True
    """
    ...

def system_gmm(spec: SystemGmmSpec) -> SystemGmmFit:
    """Estimate first-order dynamic panels by difference or system GMM.

    Parameters
    ----------
    spec : SystemGmmSpec
        Supply panel with aligned integer entities and periods, finite outcome levels y, control names and
        row-major levels x, inclusive min_lag and max_lag from two onward and two_step for efficient
        weighting. Gaps restart history. Set system for additional level equations, collapse to pool dates by
        lag, components to a positive number of leading normalized lag instruments or null to keep all, and
        windmeijer for corrected two-step uncertainty only. Retain more issuers than instruments. Controls
        must be strictly exogenous and level instruments orthogonal to issuer effects.

    Returns
    -------
    SystemGmmFit
        The estimate contains common slopes in original units, issuer-robust covariance, differenced
        residuals, serial tests and a Hansen test for overidentified two-step fits. Also returns level
        residuals, instrument metadata and any projection loadings.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("system_gmm_spec.schema.json"))["examples"][0]
    >>> "estimate" in econ.system_gmm(spec)
    True
    """
    ...

def systems(spec: SystemSpec) -> SystemFit:
    """Fit seemingly unrelated regressions or projected-design three-stage least squares on common rows.

    Parameters
    ----------
    spec : SystemSpec
        Supply unique rows and at least two named equations with aligned y, observation-major x and column
        names. Include any constant explicitly. Choose method sur (default), iterated_sur or three_stage. For
        SUR, optional restrictions give independent weights over stacked coefficients and a target. For
        three_stage, supply instruments as one shared matrix or one per equation with all exogenous columns.
        Distinct projections require cross-equation exogeneity and orthogonality to the other first-stage
        errors. Iterated SUR stops at a relative coefficient tolerance of 1e-8 or fails after max_iterations
        (default 100).

    Returns
    -------
    SystemFit
        Equation-major coefficients in supplied units, model covariance, standard errors, structural fitted
        values and residuals, McElroy R squared and convergence details. Error covariances divide by the row
        count. Gaussian log likelihood is available for SUR only.

    Raises
    ------
    TypeError
        The specification is not a dictionary.
    ValueError
        The observations or settings violate the estimator's input requirements.
    RuntimeError
        Numerical evaluation fails or a required fit cannot be resolved.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("system_spec.schema.json"))["examples"][0]
    >>> "coefficients" in econ.systems(spec)
    True
    """
    ...
