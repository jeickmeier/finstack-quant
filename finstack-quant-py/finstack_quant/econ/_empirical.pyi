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
        Supply panel.entities and panel.periods as integer keys on a balanced grid of at least two
        consecutive periods. Set panel.level in (0, 1). Align finite outcomes and boolean treated
        by row. Every unit starts untreated and at least one must enter treatment. Give increasing
        signed horizons in periods relative to onset, excluding -1. Set method to group_time
        (not_yet adds units untreated through both endpoints, varying_base uses the preceding
        period for leads, both default False), sun_abraham with never-treated comparisons,
        dynamic_twfe (other dates pooled into reference), imputation (leads fitted separately on
        untreated rows), switching for stable switches, or lp_did with projection. Optional
        rectangular covariates apply except for switching and sun_abraham.

        Only lp_did takes projection. Choose rule absorbing, reversible or one_off. Set
        stabilization to the minimum untreated history and baseline to the number of pre-entry
        outcomes to average, both positive. Give nonnegative counts of prior levels (outcome_lags)
        and changes (difference_lags). Set first_only to restrict entry to the first onset and
        balanced to freeze support across horizons. For control weighting supply either fixed
        propensity per row in (0, 1) or entry_covariates by row for a logit per risk set. Omit both
        for equal weights.

        Optional unsigned 32-bit seed requests cluster multiplier bands (draws default 999, minimum
        two, panel.level at most draws / (draws + 1)). Optional sensitivity bounds require
        inference at consecutive leads through -2 and lags from zero with a single fixed baseline.
        Set relative to a nonnegative multiple of the largest pretrend change and smoothness to the
        maximum change in trend per period in outcome units.

    Returns
    -------
    AdoptionFit
        Effects, local contrast rows, cluster counts, a pretrend test and optional bands and
        sensitivity intervals in outcome units. Covariance uses squared outcome units.
        Events retain requested horizons. Both covariance axes follow supported, the subset with
        cluster inference. The pooled estimate weights every available nonnegative horizon equally.
        Its standard error is None if any contributor lacks inference or no horizon contributes.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Panel keys, exposure paths or horizons are invalid, propensity overlap fails, or requested
        sensitivity bounds lack inference.
    RuntimeError
        A contrast or its covariance exceeds the finite range.

    Sources
    -------
    - Callaway and Sant’Anna (2021). Difference-in-Differences with Multiple Time Periods.
      https://doi.org/10.1016/j.jeconom.2020.12.001
    - Sun and Abraham (2021). Estimating dynamic treatment effects in event studies with
      heterogeneous treatment effects.
      https://doi.org/10.1016/j.jeconom.2020.09.006
    - Borusyak, Jaravel and Spiess (2024). Revisiting Event-Study Designs: Robust and Efficient
      Estimation.
      https://doi.org/10.1093/restud/rdae007
    - de Chaisemartin and D’Haultfœuille (2022). Difference-in-Differences Estimators of
      Intertemporal Treatment Effects.
      https://www.nber.org/papers/w29873
    - Dube, Girardi, Jordà and Taylor (2023). A Local Projections Approach to
      Difference-in-Differences.
      https://www.nber.org/papers/w31184

    docs/REFERENCES.md#econometrics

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
        Supply finite outcome y and treatment vectors and flat row-major controls and instruments
        matching model labels. Set model.level to fractional coverage between zero and one. Use
        classical or hc1 for cross sections, or cr0 or cr1 with panel identifiers and no intercept.
        Supply a nonempty strictly increasing finite grid of candidate slopes in outcome units per
        treatment unit or omit it for classical analytic inversion.

    Returns
    -------
    AndersonRubinSetFit
        Accepted components in outcome units per treatment unit, retained row numbers and candidate
        tests. Missing endpoints denote proven infinite tails. Truncated components stop at a grid
        boundary. Grid runs describe only the tested points. The accepted mask includes tests with
        p-values at least 1 minus model.level. Analytic inversion leaves accepted and tests empty.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The grid is empty or unordered, a candidate test is undefined, or analytic inversion lacks
        a nonsingular classical denominator.
    RuntimeError
        The reduced-form scales underflow during inversion.

    Sources
    -------
    - Anderson and Rubin (1949). Estimation of the Parameters of a Single Equation in a Complete
      System of Stochastic Equations.
      https://www.jstor.org/stable/2236803

    docs/REFERENCES.md#econometrics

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
        Supply distinct choices, positive state prior summing to one and a state-by-choice values
        matrix in utility units. Give exactly one positive price in utility per nat or interior
        capacity in nats. Set omit to an existing choice label to solve a second menu without it
        under the same constraint. At least one choice must remain.

    Returns
    -------
    AttentionFit
        Baseline policy with state probabilities, marginal shares, active choices, fixed-point diagnostics,
        price, information in nats and expected utility. Optional changed policy and largest absolute
        log-odds shift for jointly active alternatives quantify departures from IIA.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The prior, menu or utility dimensions are invalid, the price and capacity conflict, or
        deletion leaves no choices.
    RuntimeError
        The policy fails to converge or its probabilities lose normalization.

    Sources
    -------
    - Matějka and McKay (2015). Rational Inattention to Discrete Choices: A New Foundation for
      the Multinomial Logit Model.
      https://doi.org/10.1257/aer.20130047

    docs/REFERENCES.md#econometrics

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
        Supply 1 to 32 distinct slope names, finite initial coefficients with observed choices
        active, fixed positive price in utility per nat and nonempty environments. Each environment
        has ordered choices, a positive normalized state prior, state-by-choice-by-slope x and
        state-by-choice unsigned 32-bit counts with positive total. Counts weight the likelihood
        independently of the prior. Environments solve separate policies at common slopes.

    Returns
    -------
    AttentionLogitFit
        Maximum-likelihood coefficients, local observed-information standard errors, log likelihood,
        iterations and one policy per environment in input order. Price fixes the utility scale.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        An environment has inconsistent axes, no positive counts or an observed choice that is
        inactive at the starting slopes.
    RuntimeError
        A policy or likelihood solve fails or the local information cannot be inverted.

    Sources
    -------
    - Matějka and McKay (2015). Rational Inattention to Discrete Choices: A New Foundation for
      the Multinomial Logit Model.
      https://doi.org/10.1257/aer.20130047

    docs/REFERENCES.md#econometrics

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
        Supply at least two finite values on a consecutive equally spaced grid, oldest first,
        max_lag from zero to one less than sample size and standardized. Set standardized to True
        to divide every lag by the nonzero lag-zero covariance. Use False for raw autocovariances.

    Returns
    -------
    AutocovarianceFit
        Mean in input units, values from lag zero through max_lag using the full sample divisor, and an
        observation-by-lag influence matrix. Values and influences are in squared input units for raw
        estimates or unitless for standardized estimates.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The sample is too short or nonfinite, max_lag is outside the sample, standardization has
        zero variance, or the influence matrix exceeds the workspace limit.
    RuntimeError
        A centered lag product or sum overflows.

    Sources
    -------
    - Brockwell and Davis (2016). Introduction to Time Series and Forecasting, 3rd ed.
      https://doi.org/10.1007/978-3-319-29854-2

    docs/REFERENCES.md#econometrics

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
        Supply panel with aligned integer entities and consecutive periods on a balanced calendar
        and level in (0,1), finite outcomes and absorbing boolean treated in row order. Each unit
        starts untreated. Require at least two distinct onset dates, counting never-treated units
        as a separate group if present. The panel level is validated but no intervals are fitted.

    Returns
    -------
    BaconFit
        Static effect in outcome units, pair contrasts and shares and signed observation weights for treated
        rows, including total negative weight.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The panel is unbalanced, exposure reverses or there are fewer than two treatment timings.
    RuntimeError
        A cohort contrast or weighted effect exceeds the finite range.

    Sources
    -------
    - Goodman-Bacon (2018). Difference-in-Differences with Variation in Treatment Timing.
      https://www.nber.org/papers/w25018

    docs/REFERENCES.md#econometrics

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
        Supply finite aligned x and y arrays, the requested number of equal-count bins (one through
        the sample size), optional controls as a finite row matrix without a constant and optional
        groups as one integer group code per row. Equal adjusted x values stay together, so fewer
        bins may be occupied. Adjusted axes retain the original means.

    Returns
    -------
    BinscatterFit
        Mean x and y per occupied bin in increasing adjusted x order, observations per bin and zero-based bin
        membership in original row order.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The vectors are empty or misaligned, the bin count is out of range, or controls lose rank
        after removing group means.
    RuntimeError
        A control adjustment or bin mean exceeds the finite range.

    Sources
    -------
    - Cattaneo, Crump, Farrell and Feng (2024). On Binscatter.
      https://doi.org/10.1257/aer.20221576

    docs/REFERENCES.md#econometrics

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
        automatic. Supply empty rows and no names for an intercept alone. Set lower or upper or
        both in outcome units. Omit a limit for an unbounded tail. With model normal, logistic or
        extreme_value (minimum type I), values at a limit denote censoring. Use truncated_normal
        for a sample drawn strictly inside the limits.

    Returns
    -------
    CensoredFit
        Latent coefficients, error scale, observed-information coefficient covariance, log likelihood, fitted
        means and average McDonald–Moffitt derivatives in slope order. Truncated means condition on
        inclusion.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The limits are inconsistent, observations lie outside the support, too few are interior, or
        the design lacks rank.
    RuntimeError
        Likelihood optimization fails or the fitted scale or information matrix is unresolved.

    Sources
    -------
    - Tobin (1958). Estimation of Relationships for Limited Dependent Variables.
      https://doi.org/10.2307/1907382

    docs/REFERENCES.md#econometrics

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
        Supply model binary_logit, binary_probit, ordered_logit, ordered_probit or
        multinomial_logit, predictor names excluding a constant, finite complete rows x, zero-based
        responses y and distinct categories in code order. Each category must occur. Use two
        categories for binary models and at least three otherwise. Supply more rows than free
        parameters. Binary code 1 is the event and multinomial code 0 is the reference. Ordered
        models fit increasing cuts without a constant. Set effects to average (default), means or
        an object with profile in original predictor units. Optional binary threshold lies strictly
        between zero and one and defaults to 0.5, with ties classified as positive. Set brant to
        True to test proportional slopes in ordered logit. For the Hausman–McFadden test set the
        omit field to the zero-based multinomial category to drop.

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
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        A category is missing, its code is invalid or the requested threshold or diagnostic is
        incompatible with the model.
    RuntimeError
        The likelihood fails to converge or the fitted information cannot be resolved numerically.

    Sources
    -------
    - Brant (1990). Assessing Proportionality in the Proportional Odds Model for Ordinal Logistic
      Regression.
      https://doi.org/10.2307/2532457

    docs/REFERENCES.md#econometrics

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
        Supply finite groups as an array of samples. Choose method one_sample_t, paired_t,
        pooled_t, welch_t, anova, welch_anova, mann_whitney, wilcoxon, kruskal_wallis,
        van_der_waerden, median, variance_ratio, bartlett, levene, brown_forsythe, siegel_tukey,
        pearson, spearman or kendall. Pair equal-length samples by position for paired_t, two-group
        wilcoxon and correlations. Use one or two samples for wilcoxon, two for independent
        comparisons and at least two for omnibus tests. The t tests and wilcoxon accept a null mean
        or location difference in sample units (first minus second for two groups, default zero).
        Leave null at zero otherwise. Alternative defaults to two_sided, with less and greater
        available for non-omnibus tests. Central intervals use level in (0,1), default 0.95. Only
        the median test accepts median_ties above or discard. The default is below.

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
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Group counts or paired lengths are incompatible, options conflict with the test, or the
        sample gives an undefined statistic.
    RuntimeError
        The test calculation produces a nonfinite result.

    Sources
    -------
    - Welch (1947). The Generalization of Student's Problem when Several Different Population
      Variances Are Involved.
      https://doi.org/10.1093/biomet/34.1-2.28
    - R Core Team. rank tests.
      https://stat.ethz.ch/R-manual/R-devel/library/stats/html/wilcox.test.html
    - R Core Team. association tests.
      https://stat.ethz.ch/R-manual/R-devel/library/stats/html/cor.test.html

    docs/REFERENCES.md#econometrics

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
        Supply nonnegative integral counts y below 2^53 with a positive total, a predictor row per
        count in x and slope names in column order. The intercept is automatic. Select poisson or
        nb2 in model. Optional per-row log offsets (offset) and positive exposures (exposure)
        default to zero and one respectively. When both are present the offset and natural log
        exposure add.

    Returns
    -------
    CountFit
        Coefficients, rate ratios and average count derivatives in slope order, fitted counts, robust and
        model covariance, log likelihood and a one-sided overdispersion test. NB2 reports quadratic variance
        coefficient alpha.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Counts are fractional, negative, too large or all zero, exposures are nonpositive, or row
        dimensions disagree.
    RuntimeError
        The fitted mean is invalid or NB2 dispersion reaches the Poisson boundary.

    Sources
    -------
    - Cameron and Trivedi (1990). Regression-based tests for overdispersion in the Poisson model.
      https://doi.org/10.1016/0304-4076(90)90014-K

    docs/REFERENCES.md#econometrics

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
        Supply nonempty finite x and grid arrays in common units, kernel gaussian, epanechnikov,
        triangular or uniform, and bandwidth as {"fixed": h} for positive standard deviation h or
        silverman or sheather_jones for automatic selection on nonconstant data. Sheather–Jones
        uses Gaussian direct plug-in pilots. For compact kernels h is the kernel standard deviation
        in x units. The support radius is h times the square root of 5 for Epanechnikov, 6 for
        triangular or 3 for uniform.

    Returns
    -------
    DensityFit
        Density per x unit in grid order, actual bandwidth, kernel and observation count.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The grid or sample is empty or nonfinite, the bandwidth is nonpositive, or automatic
        selection has a constant sample.
    RuntimeError
        A kernel evaluation or bandwidth calculation exceeds the finite range.

    Sources
    -------
    - Sheather and Jones (1991). A Reliable Data-Based Bandwidth Selection Method for Kernel
      Density Estimation.
      https://doi.org/10.1111/j.2517-6161.1991.tb01857.x

    docs/REFERENCES.md#econometrics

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
        Supply finite score observations, cutoff, positive fixed half-width bandwidth in score
        units, polynomial degree one or two and kernel triangular, uniform or epanechnikov. Each
        side must support every leave-one-out empirical CDF slope. Repeated scores are allowed.
        Cutoff ties enter the right side.

    Returns
    -------
    DensityJumpFit
        One-sided densities and right-minus-left difference per score unit with delete-one jackknife standard
        error and two-sided normal probability when defined.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The degree or bandwidth is invalid or either side lacks enough distinct scores for a
        leave-one-out slope.
    RuntimeError
        A density estimate or its jackknife calculation exceeds the finite range.

    Sources
    -------
    - Cattaneo, Jansson and Ma (2020). Simple Local Polynomial Density Estimators.
      https://doi.org/10.1080/01621459.2019.1635480

    docs/REFERENCES.md#econometrics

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
        Supply finite aligned score, y and optional treatment arrays, a finite cutoff, degree one
        or two, kernel triangular, uniform or epanechnikov and fractional level in (0, 1). Optional
        positive bandwidth and bias_bandwidth are half widths in score units. Omitted widths use
        plug-in squared-error selection on observed support. The bias pilot uses degree plus one.
        Ties enter the right side. Omit treatment for a sharp outcome jump. Supply treatment
        receipts for a fuzzy effect per treatment unit.

    Returns
    -------
    DiscontinuityFit
        Conventional and robust bias-corrected effects, HC0 standard errors, intervals, effective rows,
        bandwidths and pilot settings. Fuzzy results linearize the effect ratio.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The arrays disagree in length, a local polynomial lacks support or a fuzzy treatment jump
        is unidentified.
    RuntimeError
        The local fit or bias correction exceeds the finite range.

    Sources
    -------
    - Calonico, Cattaneo and Titiunik (2014). Robust Nonparametric Confidence Intervals for
      Regression-Discontinuity Designs.
      https://doi.org/10.3982/ECTA11757

    docs/REFERENCES.md#econometrics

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
        cramer_von_mises, watson or lilliefors), distribution, positive simulations and unsigned
        32-bit seed. For a specified null supply parameters as [location, scale] for normal,
        logistic or gumbel (maxima), [mean] for exponential, [shape, scale] for gamma or weibull,
        or [df] for chi_squared. Locations, scales and the exponential mean use sample units. Shape
        and degrees of freedom are dimensionless. Only locations may be nonpositive.
        Positive-support families require strictly positive observations. Omit parameters for
        moment fitting on the sample and every replicate. Lilliefors requires fitted normal (sample
        standard deviation) or exponential.

    Returns
    -------
    GoodnessFit
        Sample size, test, distribution, fitted flag and parameters in input order, dimensionless statistic,
        plus-one Monte Carlo upper-tail probability, exceedances, simulations and seed. Simulation error
        depends on replicate count.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The null parameters or sample violate support, the fitted sample is constant, Lilliefors
        uses an incompatible null, or the simulation exceeds work limits.
    RuntimeError
        A simulated refit or null probability cannot be computed numerically.

    Sources
    -------
    - Anderson and Darling (1952). Asymptotic Theory of Certain “Goodness of Fit” Criteria Based
      on Stochastic Processes.
      https://doi.org/10.1214/aoms/1177729437

    docs/REFERENCES.md#econometrics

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
        Set method to two_step for corrected two-step estimation or joint for full likelihood.
        Supply y with None for each unobserved outcome, finite outcome regressors x and probit
        regressors selection on all rows, with column labels names for x and selection_names for
        selection. Both equations include an automatic intercept. Include a varying selection
        predictor and both selected and unselected cases and identify the selection correction
        separately from outcome slopes.

    Returns
    -------
    HeckmanFit
        Outcome and probit coefficients with covariance matrices, outcome error scale, error correlation and
        number of observed outcomes. Two-step outcome covariance includes first-stage uncertainty.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Selection lacks variation, too few outcomes are observed or a design is rank deficient.
    RuntimeError
        Estimation fails or the error scale, correlation or information matrix is numerically
        unresolved.

    Sources
    -------
    - Heckman (1979). Sample Selection Bias as a Specification Error.
      https://www.jstor.org/stable/1912352

    docs/REFERENCES.md#econometrics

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
        Supply finite outcomes y and flat row-major controls, treatments and excluded instruments
        with distinct control_names, treatment_names and instrument_names. Set intercept
        explicitly. Use method {"fixed": {"kappa": k}} with finite k (0 for OLS, 1 for 2SLS), liml
        or {"fuller": {"alpha": a}} with positive a. Covariance is classical or hc1 without
        clusters, or cr0 or cr1 with one integer code per row in clusters. Use empty controls and
        control_names when there are no exogenous controls. Include at least one excluded
        instrument per treatment and positive residual degrees of freedom.

    Returns
    -------
    KClassFit
        Structural coefficients in intercept, control and treatment order, covariance based on structural
        residuals holding kappa fixed, estimated kappa, ranks, partial strength and joint first-stage tests.
        Cragg–Donald and Sargan diagnostics require independent homoskedastic errors.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Labels or dimensions disagree, the instruments fail to identify the treatments, or cluster
        codes conflict with the covariance rule.
    RuntimeError
        A projection or k-class solve fails numerically.

    Sources
    -------
    - Fuller (1977). Some Properties of a Modification of the Limited Information Estimator.
      https://doi.org/10.2307/1912683
    - linearmodels. k-class and LIML formulas.
      https://bashtage.github.io/linearmodels/iv/mathematical-formula.html

    docs/REFERENCES.md#econometrics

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
        Supply aligned finite x and y arrays and a nonempty grid in x units. For a local
        polynomial, set method to {"polynomial": {"degree": d, "kernel": k, "bandwidths": hs}}.
        Use degree zero through three and a nonempty list of positive bandwidths in x units.
        A bandwidth is a standard deviation for "gaussian" and a support radius for "triangular",
        "uniform" or "epanechnikov". Multiple candidates request leave-one-out selection.
        Robust LOWESS needs at least four observations. Set method to
        {"lowess": {"span": s, "iterations": m}} with a neighborhood fraction in (0, 1]
        and a nonnegative number of reweighting passes.

    Returns
    -------
    LocalSmoothFit
        Estimated y values and positive-weight counts in grid order. The bandwidth is None for
        LOWESS. Cross-validation scores are mean squared errors in candidate order, empty for
        LOWESS or a single bandwidth.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        A radius or span is invalid or a neighborhood lacks enough independent rows, including
        during leave-one-out selection.
    RuntimeError
        A local prediction or validation score exceeds the finite range.

    Sources
    -------
    - Cleveland (1979). Robust Locally Weighted Regression and Smoothing Scatterplots.
      https://doi.org/10.1080/01621459.1979.10481038

    docs/REFERENCES.md#econometrics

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
        Supply finite predictor rows x without a constant and aligned y, linear settings including
        slope names, intercept, covariance and level, and method fixed, forward, backward,
        bidirectional, best_subset or {"general_to_specific": {"cutoff": p}} with p in (0, 1).
        Forced slope names default to none. Through-origin searches need a forced slope. Set
        omit_aliases to True for pivoted omission of dependent optional columns (default strict).
        The Gaussian criterion is bic by default, or aic, hqic or {"ebic": {"gamma": g}} with g in
        [0, 1]. Fixed and significance-based fits ignore the criterion.

    Returns
    -------
    ModelSearchFit
        Selected linear fit, evaluated terms and acceptance history, retained forced terms, omitted
        aliases, slope VIFs, deleted residuals in outcome units and studentized influence measures.
        Undefined deletion quantities are None. Intervals after selection are unadjusted for
        search.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        A required term is unknown or aliased, the search exceeds work limits, or the selection
        statistic is undefined.
    RuntimeError
        A fit or influence calculation fails numerically.

    Sources
    -------
    - Chen and Chen (2008). Extended Bayesian Information Criteria for Model Selection with Large
      Model Spaces.
      https://doi.org/10.1093/biomet/asn034

    docs/REFERENCES.md#econometrics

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
        Supply rows of finite, aligned observations, with at least eight rows, fewer variables than
        rows and nonsingular sample correlation. Each inner array contains one observation in
        variable order. For a single variable use one-element rows.

    Returns
    -------
    NormalityFit
        Sample size, marginal Jarque-Bera tests in column order and joint Jarque-Bera, Doornik-Hansen, Mardia
        skewness and kurtosis and Henze-Zirkler tests. Statistics and asymptotic p-values use population
        divisors and symmetric whitening for joint moment tests.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Rows are too few or ragged, variables are constant or linearly dependent, or pairwise work
        exceeds the limit.
    RuntimeError
        Whitening or a reference probability cannot be resolved numerically.

    Sources
    -------
    - Mardia (1970). Measures of multivariate skewness and kurtosis with applications.
      https://doi.org/10.1093/biomet/57.3.519

    docs/REFERENCES.md#econometrics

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
        Supply distinct driver names and complete finite rows of entity and period integer keys,
        outcome y and driver vector x in name order. Use at least two entities with full-rank unit
        fits. Rows may be unbalanced and in any order. Integer period gaps break lag windows. Set
        order.p >= 1 and order.q >= 0, trend to none, constant or linear and method to mg
        (equal-weight unit average), pmg (common long-run slopes) or dfe (common slopes and
        variance). All methods validate the positive PMG update cap max_iter (default 200) and
        relative slope tolerance in (0, 1) (default 1e-8).

    Returns
    -------
    PanelArdlFit
        Unit adjustments and short-run terms, long-run outcome per driver unit, covariance,
        likelihood and convergence diagnostics. Unidentified mean group ratios, nonconverged
        inference and invalid Hausman comparisons are omitted or None with warnings.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Entity-period keys repeat, lags leave too few rows, unit designs lose rank, innovation
        variance degenerates or pooled adjustment is unidentified.
    RuntimeError
        A unit fit or pooled likelihood calculation fails numerically.

    Sources
    -------
    - Pesaran, Shin and Smith (1999). Pooled Mean Group Estimation of Dynamic Heterogeneous
      Panels.
      https://doi.org/10.1080/01621459.1999.10474156

    docs/REFERENCES.md#econ-panel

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
        Supply names and observation-by-predictor x without an intercept, numeric y (1 for success,
        0 otherwise), aligned integer entities and periods with unique pairs, link logit or probit,
        and model pooled, random, correlated or conditional. The conditional model requires logit,
        drops constant-outcome entities and omits the intercept. Correlated adds entity means of
        all predictors. Random and correlated fits need multiple entities with at least one
        reporting both outcomes. Use at most 32 parameters including any intercept, entity means
        and random scale. Set quadrature to 5, 7, 10, 15 or 20 nodes for random and correlated
        models only (default 20).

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
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Keys repeat, the link or quadrature conflicts with the model, or separation or deficient
        rank prevents identification.
    RuntimeError
        The panel likelihood fails to converge or the information matrix cannot be resolved
        numerically.

    Sources
    -------
    - Mundlak (1978). On the Pooling of Time Series and Cross Section Data.
      https://doi.org/10.2307/1913646

    docs/REFERENCES.md#econ-panel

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
        Supply finite outcomes y and flat row-major x with one column per name in names. Panel
        entities and integer periods must identify unique rows. Set within to True to absorb entity
        effects, with intercept False, ar set to none and optional panel.time_effects. Otherwise
        disable panel.time_effects. Pooled fits may include an intercept and a one-step
        Prais–Winsten correction with ar set to common or individual. Use none for no AR
        correction. Choose covariance pairwise or casewise with at least two common dates per
        estimated moment, or {"driscoll_kraay": {"bandwidth": b, "kernel": k}} with integer b from
        zero through the retained date count minus one and a bartlett, parzen, tukey_hanning or
        quadratic_spectral kernel. Positive b sets scale b + 1. Quadratic spectral uses all date
        pairs at positive bandwidth.

    Returns
    -------
    PanelErrorsFit
        Coefficients in outcome units per predictor unit, sampling covariance and standard errors,
        transformed residuals, retained source rows, lag or overlap counts and any estimated AR coefficients.
        Inference is conditional on the AR estimates.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Keys repeat, AR estimates are nonstationary, dates lack overlap, the design loses rank or
        covariance is indefinite.
    RuntimeError
        A transformed regression or covariance calculation fails numerically.

    Sources
    -------
    - Driscoll and Kraay (1998). Consistent Covariance Matrix Estimation with Spatially Dependent
      Panel Data.
      https://doi.org/10.1162/003465398557825
    - Beck and Katz (1995). What To Do (and Not to Do) with Time-Series Cross-Section Data.
      https://doi.org/10.2307/2082979

    docs/REFERENCES.md#econ-panel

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
        Supply finite y and flat row-major x and z matrices labelled by names and instruments. Give
        a nonempty subset of names in endogenous. List every time-invariant predictor in invariant.
        Supply panel.entities and panel.periods as unique integer pairs for at least two entities
        with panel.time_effects False. Set intercept to add a constant in level models only. Set
        method to first_difference with no intercept, invariant columns or variance ratio,
        error_components with excluded instruments, or hausman_taylor with empty z and instruments.
        For level models variance_ratio is the nonnegative random-intercept variance divided by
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
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Regressor partitions conflict, the intercept is unsupported, too few consecutive pairs
        remain or the instruments fail to identify the slopes.
    RuntimeError
        A transformed instrumental-variable solve fails numerically.

    Sources
    -------
    - Hausman and Taylor (1981). Panel Data and Unobservable Individual Effects.
      https://doi.org/10.2307/1911406

    docs/REFERENCES.md#econ-panel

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
        Supply data with distinct slope names, finite predictor rows x without a constant, aligned
        y, entity codes and ordinal periods with unique integer pairs. Choose method fixed_f,
        random_lm, hausman (common within variance), wooldridge_ar (consecutive triples, entity
        CR1) or modified_wald (mean squared within residuals).

    Returns
    -------
    PanelTestFit
        Test statistic, reference law, degrees of freedom, upper-tail probability and original source rows.
        Singular comparisons and insufficient samples raise a validation error.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The panel lacks required observations, regressors are unidentified or a covariance contrast
        is singular.
    RuntimeError
        The variance or test statistic cannot be resolved numerically.

    Sources
    -------
    - Hausman (1978). Specification Tests in Econometrics.
      https://doi.org/10.2307/1913827

    docs/REFERENCES.md#econ-panel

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
        predictors, outcome vector, alpha from zero (ridge) to one (lasso), descending positive
        lambdas and optional mean imputation. Use ordered validation origins or integer fold_ids
        per row for exchangeable refit rows. The latter require at least two distinct refit labels,
        empty origins and zero gap. Optional adaptive weighting requires positive alpha, ridge
        pilot lambda, exponent gamma and floor on absolute standardized pilot slopes. Without a
        criterion minimize equal-fold MSE or give one fixed penalty. An explicit criterion aic,
        bic, hqic or {"ebic": {"gamma": g}} with g in [0, 1] uses active parameter counts and
        overrides validation MSE. Set post_ols to True for a classical refit at 95 percent coverage
        (default False).

    Returns
    -------
    PenaltyPathFit
        Path, selected model and splits, sorted fold labels, adaptive L1 factors and information scores when
        requested. Slopes use original predictor units. Post-selection OLS intervals are unadjusted for
        tuning or selection.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Penalties are unordered, partitions are incompatible or undersized, a validation set is
        empty, or the requested OLS refit lacks rank.
    RuntimeError
        A penalized fit fails to converge or a path score exceeds the finite range.

    Sources
    -------
    - Zou (2006). The Adaptive Lasso and Its Oracle Properties.
      https://doi.org/10.1198/016214506000000735

    docs/REFERENCES.md#econometrics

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
        Supply finite y and flat row-major x with one column per unique slope name in names,
        intercept flag and strictly increasing quantiles in (0,1). Require more rows than fitted
        terms. Use empty x and names with only an intercept. Set solver.kind to interior_point
        (exact order statistics for intercept-only models) or irls with positive max_iterations and
        relative tolerance in (0,1). Set inference.kind to hall_sheather for iid residual sparsity
        with the 95% rule, powell with positive Gaussian bandwidth in response units, or pairs with
        settings containing a 32-bit unsigned seed, replications (at least two, default 999), level
        in (0, 1) (default 0.95) and optional row-aligned cluster IDs in clusters. Whole-cluster
        resampling requires at least two groups.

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
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Probabilities are unordered or outside (0, 1), the design lacks rank, or an inference
        bandwidth or bootstrap setting is invalid.
    RuntimeError
        The solver cannot certify the fit or a covariance calculation fails numerically.

    Sources
    -------
    - Hall and Sheather (1988). On the Distribution of a Studentized Quantile.
      https://doi.org/10.1111/j.2517-6161.1988.tb01735.x
    - Koenker and Bassett (1978). Regression Quantiles.
      https://doi.org/10.2307/1913643

    docs/REFERENCES.md#econometrics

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
        Supply at least three consecutive finite observations in y, test and optional x (predictor
        rows excluding the automatic intercept) or volatility (GARCH settings). Omit both for
        residuals. reset requires x and order (highest fitted power, at least two).
        likelihood_ratio and score require x and additions (aligned extra columns). white,
        breusch_pagan, glejser, harvey and breusch_godfrey require x. Supply positive lag order for
        breusch_godfrey, arch, box_pierce and ljung_box, with optional fit_df (default zero) for
        the last three. bds needs order (embedding dimension at least two, leaving at least three
        embedded rows) and positive epsilon in innovation units. Require order below the row count
        for every test using it. Omit order, additions, epsilon and fit_df outside their listed
        tests. Never combine x and volatility. Use durbin_watson without a lag order. For sign_bias
        omit x and supply standardized innovations directly or use volatility.

    Returns
    -------
    DiagnosticFit
        Test, effective row count, dimensionless statistic, law, applicable degrees of freedom and nominal
        p-value. Durbin-Watson is descriptive. Fitted degrees reduce portmanteau degrees or the ARCH
        multiplier.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The test and options conflict, lag or power order is invalid or a required regression lacks
        variation or rank.
    RuntimeError
        A fitted innovation or diagnostic statistic exceeds the finite range.

    Sources
    -------
    - Ljung and Box (1978). On a measure of lack of fit in time series models.
      https://doi.org/10.1093/biomet/65.2.297

    docs/REFERENCES.md#econometrics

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
        Supply finite y and flat row-major x with one column per unique slope name in names,
        intercept flag, positive max_iterations per refinement and relative tolerance in (0,1). Use
        empty x and names for an intercept alone. Set method.kind to huber (cutoff 1.345), bisquare
        (4.685), fast_s or mm. For fast_s and mm provide a nonnegative 32-bit seed and positive
        starts for elemental subsamples, with more than twice as many observations as coefficients.
        S uses the normalized bisquare at 1.54764 and target 0.5. MM retains that scale while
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
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The design or iteration settings are invalid, residual scale is zero, or no full-rank
        Fast-S start has positive scale.
    RuntimeError
        The scale equation or robust refinement fails to converge.

    Sources
    -------
    - Huber (1964). Robust Estimation of a Location Parameter.
      https://doi.org/10.1214/aoms/1177703732
    - Salibián-Barrera and Yohai (2006). A Fast Algorithm for S-Regression Estimates.
      https://doi.org/10.1198/106186006X113629
    - Yohai (1987). High Breakdown-Point and High Efficiency Robust Estimates for Regression.
      https://doi.org/10.1214/aos/1176350366

    docs/REFERENCES.md#econometrics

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
        Supply regression with finite design rows x, outcomes y, slope names, intercept flag and
        optional inverse-variance weights. For clustering, supply regression.groups as one string
        vector per dimension and set adjust to True for CR1 at each intersection (default False).
        For spatial covariance use empty groups, leave adjust False and supply conley with
        coordinates in row order, metric euclidean in cutoff units or haversine for latitude and
        longitude in degrees with cutoff in km (latitude within ±90 and longitude within ±180),
        positive cutoff and bartlett (False for uniform inclusive). Optional integer periods and
        max_lag together add a Bartlett time taper. A max_lag of zero restricts pairs to the same
        period. Set project (default False) to True to truncate negative eigenvalues instead of
        rejecting indefinite estimates.

    Returns
    -------
    SandwichFit
        Coefficient labels, estimates, covariance and standard errors in original units, counts by increasing
        cluster intersection mask and number of clipped eigenvalues.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Cluster and spatial options conflict, groups or coordinates are invalid, the design lacks
        rank or covariance is indefinite without projection.
    RuntimeError
        The covariance eigensolver fails or a weighted sum overflows.

    Sources
    -------
    - Cameron, Gelbach and Miller (2011). Robust Inference With Multiway Clustering.
      https://doi.org/10.1198/jbes.2010.07136
    - Conley (1999). GMM Estimation with Cross Sectional Dependence.
      https://doi.org/10.1016/S0304-4076(98)00084-0

    docs/REFERENCES.md#econometrics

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
        Supply aligned finite x and y arrays, a grid within the x range, degree one through five
        and strictly increasing interior knots in x units. Use penalty none, {"ridge": strength} or
        {"roughness": strength} with positive strength on squared coefficients or squared second
        differences. Roughness requires at least three basis columns (degree + 1 + knot count).
        Supply controls and grid_controls together as unpenalized row matrices in observation and
        prediction order, with equal widths and no constant.

    Returns
    -------
    SplineFit
        Predictor grid, fitted responses, basis rows and coefficients in increasing basis order followed by
        control coefficients.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Knots are unordered or outside the interior, grid points require extrapolation, controls
        conflict, or the penalized design lacks rank.
    RuntimeError
        The basis or fitted response exceeds the finite range.

    Sources
    -------
    - Eilers and Marx (1996). Flexible smoothing with B-splines and penalties.
      https://doi.org/10.1214/ss/1038425655

    docs/REFERENCES.md#econometrics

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
        Supply data with distinct slope names, finite predictor rows x excluding a constant,
        aligned y, integer entities and ordinal periods with unique pairs. Choose method between
        (equal entity weights), first_difference (adjacent dates only), random (Swamy–Arora GLS),
        mundlak (add means of varying slopes) or absorb (supply effects as one or more categorical
        code vectors, each aligned with y, including every desired effect). Omit effects otherwise.
        Set level strictly between zero and one. Optional covariance defaults to classical and
        allows cr0 or cr1 for entity clustering. Use cr0_two_way or cr1_two_way for entity-period
        clustering except with between.

    Returns
    -------
    StaticPanelFit
        Linear fit with transformed residuals, original source rows per estimate row and applicable variance
        components or absorption diagnostics. First differences and absorbed regressions omit a constant.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Keys repeat, the transformation leaves too few independent rows, or effects or covariance
        conflict with the method.
    RuntimeError
        The absorption projection or transformed solve fails numerically.

    Sources
    -------
    - Swamy and Arora (1972). The Exact Finite Sample Properties of the Estimators of
      Coefficients in the Error Components Regression Models.
      https://ideas.repec.org/a/ecm/emetrp/v40y1972i2p261-75.html

    docs/REFERENCES.md#econ-panel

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
        Supply panel with aligned integer entities and periods, finite outcome levels y, control
        names and flat row-major levels x excluding a constant (empty for no controls), inclusive
        min_lag and max_lag from two through the row count minus one and two_step for efficient
        weighting. Gaps restart history. Set system for additional level equations, collapse to
        pool dates by lag, components to a positive number of leading normalized lag instruments or
        omit it to keep all, and windmeijer for corrected two-step uncertainty only. Retain more
        issuers than instruments. Controls must be strictly exogenous and level instruments
        orthogonal to issuer effects.

    Returns
    -------
    SystemGmmFit
        The estimate contains common slopes in original units, issuer-robust covariance, differenced
        residuals, serial tests and a Hansen test for overidentified two-step fits. Also returns level
        residuals, instrument metadata and any projection loadings.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        The lag window is invalid, too few issuers contribute, a component boundary is unresolved,
        or correction is requested without two-step weighting.
    RuntimeError
        The moment solve or two-step weighting fails numerically.

    Sources
    -------
    - Blundell and Bond (1998). Initial conditions and moment restrictions in dynamic panel data
      models.
      https://doi.org/10.1016/S0304-4076(98)00009-8

    docs/REFERENCES.md#econ-panel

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
        Supply unique row labels in rows and at least two named equations, no more than the row
        count, with aligned y, observation-major x and column names. Include any constant
        explicitly. Choose method sur (default), iterated_sur or three_stage. For SUR, optional
        restrictions give independent weights over stacked coefficients and a target. For
        three_stage, omit restrictions and supply instruments as an array containing one shared
        matrix or one per equation with all exogenous columns. Each matrix needs at least as many
        columns as the corresponding equation and at most as many as there are rows. Distinct
        projections require cross-equation exogeneity and orthogonality to the other first-stage
        errors. Iterated SUR stops at relative coefficient tolerance in (0, 1) (default 1e-8) or
        fails after max_iterations (positive, default 100).

    Returns
    -------
    SystemFit
        Equation-major coefficients in supplied units, model covariance, standard errors, structural fitted
        values and residuals, McElroy R squared and convergence details. Error covariances divide by the row
        count. Gaussian log likelihood is available for SUR only.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains an unsupported object type.
    ValueError
        Equations or instruments are misaligned, restrictions are dependent, identification fails
        or residual covariance is singular.
    RuntimeError
        The restriction solve fails numerically or iterated SUR exhausts its update budget.

    Sources
    -------
    - Zellner (1962). An Efficient Method of Estimating Seemingly Unrelated Regressions and Tests
      for Aggregation Bias.
      https://doi.org/10.1080/01621459.1962.10480664
    - Zellner and Theil (1962). Three-Stage Least Squares: Simultaneous Estimation of
      Simultaneous Equations.
      https://doi.org/10.2307/1911287

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("system_spec.schema.json"))["examples"][0]
    >>> "coefficients" in econ.systems(spec)
    True
    """
    ...
