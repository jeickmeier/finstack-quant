"""Analyze historical series, innovations and frozen forecasts.

>>> from finstack_quant import econ
>>> import json
>>> spec = json.loads(econ.schema.get("calendar_spec.schema.json"))["examples"][0]
>>> econ.calendar_sample(spec)["frequency"]
4
"""

from __future__ import annotations
from typing import NotRequired, TypedDict

from finstack_quant.core.math.stats import MatrixInput
from finstack_quant._wire.econ import (
    AccuracyFit,
    AccuracySpec,
    ArSpectrumFit,
    ArSpectrumSpec,
    ArdlBoundsFit,
    ArdlBoundsSpec,
    BaxterKingFit,
    BaxterKingSpec,
    BeveridgeNelsonFit,
    BeveridgeNelsonSpec,
    BoostedHpFit,
    BoostedHpSpec,
    BubbleFit,
    BubbleSpec,
    BurgSpectrumFit,
    BurgSpectrumSpec,
    CalendarFit,
    CalendarSpec,
    CointegratingFit,
    CointegratingSpec,
    CorrelatedComponentsFit,
    CorrelatedComponentsSpec,
    FilterResponseFit,
    FilterResponseSpec,
    FourierFilterFit,
    FourierFilterSpec,
    FundamentalnessFit,
    FundamentalnessSpec,
    HamiltonFit,
    HamiltonSpec,
    IdentificationFit,
    IdentificationMethod,
    IdentificationSpec,
    LongRunFit,
    LongRunSpec,
    MidasFit,
    MidasSpec,
    PanelCausalityFit,
    PanelCausalitySpec,
    PanelCointFit,
    PanelCointSpec,
    PanelRootFit,
    PanelRootSpec,
    PanelVarFit,
    PanelVarSpec,
    PeriodogramTestFit,
    PeriodogramTestSpec,
    ProjectionStudyFit,
    ProjectionStudySpec,
    QuantileVarFit,
    QuantileVarSpec,
    ResidualCointFit,
    ResidualCointSpec,
    RootFit,
    RootSpec,
    SeparationFit,
    SeparationSpec,
    ShockFit,
    ShockInference,
    ShockScale,
    ShockSpec,
    ShockSummaryFit,
    ShockSummarySpec,
    ShockTestsFit,
    ShockTestsSpec,
    StabilityFit,
    StabilitySpec,
    StructuralProjectionFit,
    StructuralProjectionSpec,
    SvarmaFit,
    SvarmaSpec,
    SvecFit,
    SvecSpec,
    TransferFit,
    TransferSpec,
    VarAnalysisFit,
    VarAnalysisSpec,
    VarBootstrapSpec,
    VarConditions,
    VarSpec,
    VarianceShiftFit,
    VarianceShiftSpec,
    VarianceTestsFit,
    VarianceTestsSpec,
    VecmSystemFit,
    VecmSystemSpec,
)

def ar_spectrum(spec: ArSpectrumSpec) -> ArSpectrumFit:
    """Estimate the stationary spectrum of an autoregression by conditional least squares.

    Parameters
    ----------
    spec : ArSpectrumSpec
        Supply finite y in chronological order, optional consecutive integer periods, positive order,
        intercept flag and strictly increasing frequency grid in cycles per observation from 0 to 0.5.
        Allow at least one residual degree of freedom after lag conditioning. A nonstationary fit,
        singular design or zero innovation variance fails.

    Returns
    -------
    ArSpectrumFit
        AR coefficients in lag order, optional constant, fitted row count and transfer response with
        two-sided spectral density per cycle per observation. The innovation variance divides the
        residual sum of squares by the fitted row count. The constant affects the level only.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The dates have gaps, the frequency grid is invalid or the requested order leaves a singular,
        degenerate or unstable fit.
    RuntimeError
        The innovation variance or spectral response cannot be resolved numerically.

    Sources
    -------
    - Brockwell and Davis (2016). Introduction to Time Series and Forecasting.
      https://doi.org/10.1007/978-3-319-29854-2

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("ar_spectrum_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.ar_spectrum(spec)
    True
    """
    ...

def ardl_bounds(spec: ArdlBoundsSpec) -> ArdlBoundsFit:
    """Select a linear or asymmetric ARDL and test for a conditional levels relationship.

    Parameters
    ----------
    spec : ArdlBoundsSpec
        Supply finite consecutive y and row-wise x levels in names order. Each candidate order has p
        >= 1 and one q >= 0 per original driver. Use criterion aic, bic or hq, case none,
        restricted_constant, constant, restricted_trend or trend, and a nonnegative step horizon. List
        driver names in asymmetric to split changes by sign. Omit for a linear model. The default
        assumes no I(2) series. Setting known_i2 rejects bounds testing. Supply alpha in (0, 0.5) and
        reference kind critical with matched f and optional t pairs in I(0), I(1) order, asymptotic
        for a 50,000-draw large-sample approximation (1–10 expanded drivers at 1%, 5%, 10%), or
        simulation with draws and seed, optionally periods for a different null sample size.

    Returns
    -------
    ArdlBoundsFit
        Selected order, common-sample scores, error correction terms, level coefficients and aligned
        predictions, long-run slopes, standard errors, step multipliers, symmetry and bounds decisions. A
        restricted constant or trend precludes t bounds. An unresolved adjustment fails the fit.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The orders or critical bounds are invalid, an I(2) series is flagged, the design loses rank or
        the adjustment cannot be identified.
    RuntimeError
        The long-run estimates, standard errors or simulated null statistics exceed numerical range.

    Sources
    -------
    - Pesaran, Shin and Smith (2001). Bounds testing approaches to the analysis of level
      relationships.
      https://doi.org/10.1002/jae.616

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("ardl_bounds_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.ardl_bounds(spec)
    True
    """
    ...

def baxter_king(spec: BaxterKingSpec) -> BaxterKingFit:
    """Extract a symmetric Baxter–King band-pass cycle.

    Parameters
    ----------
    spec : BaxterKingSpec
        Supply finite chronological levels y and optional consecutive integer periods (default zero-based).
        Set low and high to the shortest and longest periods in samples with 2 <= low < high, and order to
        the positive truncation length on each side. At least one full window is required.

    Returns
    -------
    BaxterKingFit
        Zero-sum weights ordered from earliest to latest, interior periods, cycle and remaining trend in
        level units, and endpoint losses. This is a two-sided historical decomposition.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Dates have gaps, the cutoff periods cannot be distinguished or fewer than 2 × order + 1
        observations are available.
    RuntimeError
        A weighted cycle or implied trend exceeds finite range.

    Sources
    -------
    - Baxter and King (1999). Measuring Business Cycles: Approximate Band-Pass Filters for
      Economic Time Series.
      https://doi.org/10.1162/003465399558454

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("baxter_king_spec.schema.json"))["examples"][0]
    >>> "periods" in econ.baxter_king(spec)
    True
    """
    ...

def beveridge_nelson(spec: BeveridgeNelsonSpec) -> BeveridgeNelsonFit:
    """Compute a Beveridge–Nelson trend from an ARIMA growth model.

    Parameters
    ----------
    spec : BeveridgeNelsonSpec
        Supply finite chronological levels y, optional consecutive integer periods (default zero-based),
        nonnegative AR and MA orders p and q of first differences, and intercept to include a constant.
        Choose method css (zero initial shocks), exact (stationary initial state), or css_exact (conditional
        start for exact estimation). Growth must be stationary with invertible positive-sign MA terms.
        Optional fixed supplies ar, ma, constant (equation intercept, zero if disabled), positive variance,
        and empty seasonal_ar, seasonal_ma and regression lists. Omit fixed to estimate on the full sample.

    Returns
    -------
    BeveridgeNelsonFit
        Long-horizon trend and transitory cycle in level units from the first scored innovation, periods,
        leading loss, drift per period, ARIMA estimates and long-run innovation loading. Each projection uses the
        filtered growth state through that date.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Dates have gaps, the ARIMA parameters are inadmissible or the long-run denominator is
        unresolved.
    RuntimeError
        ARIMA estimation fails numerically or the long-run loading overflows.

    Sources
    -------
    - Beveridge and Nelson (1981). A new approach to decomposition of economic time series into
      permanent and transitory components with particular attention to measurement of the
      ‘business cycle’.
      https://doi.org/10.1016/0304-3932(81)90040-4

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("beveridge_nelson_spec.schema.json"))["examples"][0]
    >>> "periods" in econ.beveridge_nelson(spec)
    True
    """
    ...

def boosted_hp(spec: BoostedHpSpec) -> BoostedHpFit:
    """Select a boosted HP pass count by modified BIC or a residual ADF rule.

    Parameters
    ----------
    spec : BoostedHpSpec
        Supply at least three finite levels y with optional consecutive integer periods (default zero-based),
        positive lambda on squared second differences, and positive max_iterations including the first HP
        fit. Set stopping to bic for minimum Phillips–Shi criterion, or to an adf object containing test
        (lags and regression none, constant or trend) and alpha strictly between zero and one. Degenerate
        cycles are invalid.

    Returns
    -------
    BoostedHpFit
        Chosen two-sided HP decomposition, selection rule and scores by pass. BIC searches the entire grid,
        preferring earlier ties. ADF stops at the first MacKinnon p-value below alpha, or retains the final
        pass if none qualifies. These probabilities are stopping diagnostics.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The penalty, stopping rule or dates are invalid, or a residual cycle or ADF design is
        degenerate.
    RuntimeError
        An HP solve fails numerically or the stopping score overflows.

    Sources
    -------
    - Phillips and Shi (2019, revised 2020). Boosting: Why You Can Use the HP Filter.
      https://arxiv.org/abs/1905.00175

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("boosted_hp_spec.schema.json"))["examples"][0]
    >>> "scores" in econ.boosted_hp(spec)
    True
    """
    ...

def bubble_scan(spec: BubbleSpec) -> BubbleFit:
    """Test for explosive episodes with fixed-start SADF and moving-start GSADF and date sustained exceedances.

    Parameters
    ----------
    spec : BubbleSpec
        Supply y as consecutive finite levels, first as the initial signed 32-bit integer period (default
        zero), and min_window as the minimum number of usable ADF regression rows, greater than lags + 2. The
        intercept and number of lagged differences (lags, default zero) are fixed across windows. Duration is
        the minimum run of consecutive significant endpoints (duration, default one). Choose calibration
        gaussian_walk (default), wild_normal or wild_rademacher for independent normal increments or observed
        increments multiplied by independent normal or random sign weights. Supply a nonnegative integer seed
        through 2^53 - 1 and at least two replications. The upper critical probability level defaults to 0.95
        and must lie in (0, replications / (replications + 1)].

    Returns
    -------
    BubbleFit
        Right-tail unit-root tests with simulated critical values and inclusive add-one p-values, the dated
        expanding and backward-supremum paths and pointwise critical sequences. Episodes are inclusive
        intervals on each path meeting duration, without conditioning on the global decision. Singular
        windows and excessive scans fail the request.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The window is too short, the requested quantile is unattainable, dates or seed are out of
        range or the scan exceeds the work limit.
    RuntimeError
        A recursive ADF statistic cannot be resolved or a simulated null path fails.

    Sources
    -------
    - Phillips, Wu and Yu (2011). Explosive Behavior in the 1990s Nasdaq: When Did Exuberance
      Escalate Asset Values?.
      https://doi.org/10.1111/j.1468-2354.2010.00625.x
    - Phillips, Shi and Yu (2015). Testing for Multiple Bubbles: Historical Episodes of
      Exuberance and Collapse in the S&P 500.
      https://doi.org/10.1111/iere.12132

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("bubble_spec.schema.json"))["examples"][0]
    >>> "sadf" in econ.bubble_scan(spec)
    True
    """
    ...

def burg_spectrum(spec: BurgSpectrumSpec) -> BurgSpectrumFit:
    """Estimate a stationary autoregressive spectrum by Burg recursion with optional AIC order selection.

    Parameters
    ----------
    spec : BurgSpectrumSpec
        Supply finite nonconstant chronological y, optional consecutive integer periods, a positive
        order below sample size, aic enabled to compare orders zero through order or disabled to use
        the fixed order, and increasing frequency grid in cycles per observation from zero through
        0.5. The mean is removed before the forward and backward error updates. Unresolved or unstable
        steps fail.

    Returns
    -------
    BurgSpectrumFit
        Selected lag order, autoregressive coefficients, innovation variance, AIC differences and the
        innovation response with two-sided spectral density per cycle per observation.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The series lacks variation, dates have gaps, the order exceeds available history or the
        frequency grid is invalid.
    RuntimeError
        The recursion or spectral calculation cannot produce a finite result.

    Sources
    -------
    - Burg (1975). Maximum Entropy Spectral Analysis.
      https://sep.sites.stanford.edu/publications/theses/maximum-entropy-spectral-analysis-sep-6-1975

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("burg_spectrum_spec.schema.json"))["examples"][0]
    >>> "order" in econ.burg_spectrum(spec)
    True
    """
    ...

def calendar_sample(spec: CalendarSpec) -> CalendarFit:
    """Freeze fiscal vintages and separate edge losses from gaps on each entity calendar.

    Parameters
    ----------
    spec : CalendarSpec
        Supply positive frequency in periods per year, inclusive integer origin and sample with
        release rows in any order, names, units, peers and positive lag and lead distances. The fiscal
        end must be on or before data_cutoff and the publication date on or before as_of, both in days
        since 1970-01-01. Frequency labels the grid without resampling. A revision can replace a value
        with a missing cell.

    Returns
    -------
    CalendarFit
        Selected rows, input positions and cell masks with original units plus separate counts for endpoints,
        interior gaps, missing values and retained cells per shift and column.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Frequency is zero or the sample contains malformed rows, even among releases beyond the
        cutoff.
    RuntimeError
        A difference between selected values is outside the finite range.

    Sources
    -------
    - Croushore and Stark (2001). A real-time data set for macroeconomists.
      https://www.sciencedirect.com/science/article/pii/S0304407601000720

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("calendar_spec.schema.json"))["examples"][0]
    >>> "origin" in econ.calendar_sample(spec)
    True
    """
    ...

def cointegrating_regression(spec: CointegratingSpec) -> CointegratingFit:
    """Estimate a long-run relationship among integrated series with FMOLS, CCR or DOLS.

    Parameters
    ----------
    spec : CointegratingSpec
        Supply data with a finite level vector y and observation-major rows x of integrated
        regressors, aligned oldest first at equal intervals. Choose regression none, constant or
        trend, method fmols, ccr or dols, nonnegative bandwidth in periods and kernel (bartlett,
        parzen, tukey_hanning or quadratic_spectral). Specify nonnegative lags and leads for DOLS
        changes, including the current change. Both must be zero otherwise. Use complete series and a
        full-rank design.

    Returns
    -------
    CointegratingFit
        Zero-based original row indices, deterministic coefficients, slopes in input order, structural
        residuals in y units, long-run covariance corrections and slope covariance. DOLS drops
        boundary rows without every requested change. Its reported level residuals exclude short-run
        difference terms.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The difference window is incompatible with the estimator, the design loses rank or conditional
        variance is nonpositive.
    RuntimeError
        A numerical solve or covariance calculation fails.

    Sources
    -------
    - Phillips and Hansen (1990). Statistical Inference in Instrumental Variables Regression with
      I(1) Processes.
      https://doi.org/10.2307/2297545
    - Park (1992). Canonical Cointegrating Regressions.
      https://doi.org/10.2307/2951679
    - Stock and Watson (1993). A Simple Estimator of Cointegrating Vectors in Higher Order
      Integrated Systems.
      https://doi.org/10.2307/2951763

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("cointegrating_spec.schema.json"))["examples"][0]
    >>> "slopes" in econ.cointegrating_regression(spec)
    True
    """
    ...

def correlated_components(spec: CorrelatedComponentsSpec) -> CorrelatedComponentsFit:
    """Filter and smooth correlated permanent and transitory components of a level series.

    Parameters
    ----------
    spec : CorrelatedComponentsSpec
        Supply finite chronological levels y, optional consecutive integer periods (default zero-based),
        random-walk drift per period, two stable AR coefficients ar for the cycle, positive trend_sd and
        cycle_sd in level units and shock correlation strictly between minus and plus one. Supply
        initial_mean for trend, cycle and lagged cycle at the first date, and their row-major 3 by 3
        initial_covariance in squared level units.

    Returns
    -------
    CorrelatedComponentsFit
        Filtered and full-sample smoothed trend and cycle in level units for every period, with Gaussian log
        likelihood conditional on the supplied prior and parameters. Observations are the exact sum of the
        two states.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The cycle is unstable, shock or initial covariance is invalid, or observations are nonfinite
        or irregular.
    RuntimeError
        The state update or smoothing pass fails numerically.

    Sources
    -------
    - Morley, Nelson and Zivot (2003). Why Are the Beveridge-Nelson and Unobserved-Components
      Decompositions of GDP So Different?.
      https://doi.org/10.1162/003465303765299765

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("correlated_components_spec.schema.json"))["examples"][0]
    >>> "periods" in econ.correlated_components(spec)
    True
    """
    ...

def filter_response(spec: FilterResponseSpec) -> FilterResponseFit:
    """Evaluate idealized trend and cycle filter responses.

    Parameters
    ----------
    spec : FilterResponseSpec
        Supply increasing frequency grid in cycles per observation from zero to 0.5 and a filter
        object. Use a single key, such as {"hp_cycle": {"lambda": 1600}}. Choose hp_cycle or hp_trend
        with nonnegative lambda, baxter_king with shortest and longest periods low and high in
        observations and positive truncation order, or hamilton_difference with positive horizon in
        observations. The difference response is a benchmark, independent of fitted Hamilton slopes.

    Returns
    -------
    FilterResponseFit
        Signed real and imaginary weights, absolute gain and phase in radians for each frequency.
        Phase is None at zero gain. Symmetric negative responses carry phase pi.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The frequency grid, HP penalty, band-pass window or difference horizon is invalid, or the
        request exceeds the work limit.
    RuntimeError
        A response weight cannot be accumulated within numerical range.

    Sources
    -------
    - Brockwell and Davis (2016). Introduction to Time Series and Forecasting.
      https://doi.org/10.1007/978-3-319-29854-2
    - Hodrick and Prescott (1997). Postwar U.S. Business Cycles: An Empirical Investigation.
      https://business.columbia.edu/faculty/research/postwar-us-business-cycles-empirical-investigation
    - Baxter and King (1999). Measuring Business Cycles: Approximate Band-Pass Filters for
      Economic Time Series.
      https://doi.org/10.1162/003465399558454

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("filter_response_spec.schema.json"))["examples"][0]
    >>> "gain" in econ.filter_response(spec)
    True
    """
    ...

def forecast_accuracy(spec: AccuracySpec) -> AccuracyFit:
    """Compare point forecasts on matched vintages with seasonal scaling and nested tests.

    Parameters
    ----------
    spec : AccuracySpec
        Supply evaluation with ordered models, schedule, frozen forecasts, dated actuals and as_of day
        as in evaluate_forecasts. Use days since 1970 and integer fiscal ordinals. Set season to the
        positive lag in periods for MASE. Include actuals before the first target, available by the
        earliest scheduled cutoff, and verified base release IDs for Theil U2. Optional nested pairs
        [restricted, enclosing] use exact model names for Clark–West tests. Omit nested to skip the
        tests.

    Returns
    -------
    AccuracyFit
        Evaluation audit and group scores in summary order. MAPE and sMAPE are percentages. MASE uses
        exact seasonal pairs. Theil U1 divides RMSE by the sum of forecast and actual RMS. U2 compares
        RMSE with an unchanged issue-time base. Undefined ratios and unsupported one-sided test
        statistics are None. Groups without common matches retain their training scale and have empty
        metrics.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The archive is invalid, season is zero or a nested pair is duplicated or uses an unknown
        model.
    RuntimeError
        The Theil error decomposition cannot be resolved numerically.

    Sources
    -------
    - Hyndman and Koehler (2006). Another Look at Measures of Forecast Accuracy.
      https://doi.org/10.1016/j.ijforecast.2006.03.001
    - Clark and West (2006). Approximately Normal Tests for Equal Predictive Accuracy in Nested
      Models.
      https://www.nber.org/papers/t0326

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("accuracy_spec.schema.json"))["examples"][0]
    >>> "evaluation" in econ.forecast_accuracy(spec)
    True
    """
    ...

def fourier_filter(spec: FourierFilterSpec) -> FourierFilterFit:
    """Reconstruct a historical band of a regularly sampled series by Fourier projection.

    Parameters
    ----------
    spec : FourierFilterSpec
        Supply at least three finite y values in time order and optional consecutive integer periods. Set low
        and high to inclusive cutoffs in cycles per observation with 0 <= low <= high <= 0.5. The band must
        contain a Fourier bin. This full-sample circular filter uses future observations and is unsuitable
        for real-time signals.

    Returns
    -------
    FourierFilterFit
        Filtered component and remainder in original units and input order, plus the retained nonnegative
        frequency bins and their frequencies. A zero lower cutoff retains the sample mean.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Dates have gaps, the frequency band excludes all Fourier bins or the transform exceeds the
        work limit.
    RuntimeError
        A reconstructed component or remainder exceeds finite range.

    Sources
    -------
    - Brockwell and Davis (2016). Introduction to Time Series and Forecasting.
      https://doi.org/10.1007/978-3-319-29854-2

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("fourier_filter_spec.schema.json"))["examples"][0]
    >>> "bins" in econ.fourier_filter(spec)
    True
    """
    ...

def fundamentalness(spec: FundamentalnessSpec) -> FundamentalnessFit:
    """Test Wold innovation predictability and information sufficiency.

    Parameters
    ----------
    spec : FundamentalnessSpec
        Supply innovations as complete, centered Wold residual rows in chronological order. Choose a Bartlett
        bandwidth greater than one and smaller than the observation count for the Chen–Choi–Escanciano
        Gaussian-kernel spectral test. Optionally supply factors as aligned complete information-factor rows
        and positive lags for Forni–Gambetti shock regressions with a constant. Use lags zero when factors
        are absent. Degenerate variance, rank loss, misalignment and excessive work raise errors.

    Returns
    -------
    FundamentalnessFit
        Upper-tail asymptotic normal p-value and centered spectral statistic for fundamentalness under
        independent non-Gaussian shocks. When factors are present, also returns one joint F test of all
        lagged factor coefficients per innovation, in column order. Rejection indicates remaining
        predictability.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Innovations and factors are misaligned, bandwidth or lags are invalid or an auxiliary
        regression is singular.
    RuntimeError
        The standardized spectral statistic cannot be represented.

    Sources
    -------
    - Chen, Choi and Escanciano (2017). Testing for fundamental vector moving average
      representations.
      https://doi.org/10.3982/QE393
    - Forni and Gambetti (2014). Sufficient information in structural VARs.
      https://doi.org/10.1016/j.jmoneco.2014.04.005

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("fundamentalness_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.fundamentalness(spec)
    True
    """
    ...

def hamilton(spec: HamiltonSpec) -> HamiltonFit:
    """Separate a historical trend from Hamilton regression errors.

    Parameters
    ----------
    spec : HamiltonSpec
        Supply finite chronological levels y and optional consecutive integer periods (default
        zero-based). Set horizon to the positive lead in periods and lags to the positive number of
        consecutive levels ending at the forecast origin. OLS includes an intercept and requires full
        rank and residual degrees of freedom.

    Returns
    -------
    HamiltonFit
        Fitted trend and residual cycle in level units at retained target periods, leading count lost_start,
        and coefficients in intercept then newest-first lag order. The full-sample coefficients use future
        data.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Dates have gaps, a lead or lag count is zero, or the trimmed design lacks rank or residual
        degrees of freedom.
    RuntimeError
        A coefficient, residual or trend overflows during rescaling.

    Sources
    -------
    - Hamilton (2017, working paper). Why You Should Never Use the Hodrick-Prescott Filter.
      https://public.econ.duke.edu/~boller/Econ.883/Hamilton_wp_17.pdf

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("hamilton_spec.schema.json"))["examples"][0]
    >>> "periods" in econ.hamilton(spec)
    True
    """
    ...

def identify(spec: IdentificationSpec) -> IdentificationFit:
    """Identify structural shocks and admissible impulse responses from a reduced-form VAR.

    Parameters
    ----------
    spec : IdentificationSpec
        Supply the nested spec with ordered series names, positive lags, intercept indicator and final
        response horizon. Give flat row-major coefficients by equation (optional intercept first, then
        each lag block), positive definite covariance and optional aligned innovation rows flattened
        by date. Method is 'cholesky', 'long_run' or one object for supplied, system, rotations,
        proxy, horizon_share or frequency_share. Use zero-based series, shock and horizon indices,
        one-standard-deviation shocks and radians per period. Optional consecutive integer periods
        label innovation rows and narrative dates, defaulting to zero-based row indices. Free A or B
        cells are None. Require stable dynamics for long-run and spectral criteria. Use finite
        explicit search budgets for restrictions, and align the proxy instrument with innovations.

    Returns
    -------
    IdentificationFit
        Selected row-major impact factor, admissible factors and orthogonal rotations, unit shock scales,
        response envelopes from zero through H in horizon, response, shock order, restriction rejection
        counts, structural system coefficients, maximum share or proxy relevance and confidence sets where
        applicable. Sampled envelopes describe the retained draws only. Only the target column is identified
        by a single proxy or maximum-share criterion.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Dimensions or restrictions conflict, covariance is singular or the identification criterion
        requires stability and the VAR is unstable.
    RuntimeError
        A rotation, proxy statistic or response calculation fails numerically.

    Sources
    -------
    - Arias, Rubio-Ramírez and Waggoner (2014). Inference Based on SVARs Identified with Sign and
      Zero Restrictions: Theory and Applications.
      https://www.federalreserve.gov/pubs/ifdp/2014/1100/default.htm
    - Montiel Olea, Stock and Watson (2021). Inference in Structural Vector Autoregressions
      identified with an external instrument.
      https://doi.org/10.1016/j.jeconom.2020.05.014

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("identification_spec.schema.json"))["examples"][0]
    >>> "impact" in econ.identify(spec)
    True
    """
    ...

def long_run_covariance(spec: LongRunSpec) -> LongRunFit:
    """Estimate a multivariate long-run covariance with optional first-order VAR prewhitening.

    Parameters
    ----------
    spec : LongRunSpec
        Supply names in series order, flat row-major finite scores, optional increasing integer periods,
        demean and prewhiten flags, and bandwidth from zero through the effective row count minus one. Kernel
        choices are bartlett, parzen, tukey_hanning and quadratic_spectral. Positive bandwidth sets the scale
        to bandwidth plus one periods. Use divisor rows, rows_minus_one or sum. Prewhitening requires
        consecutive periods and a stable nonsingular no-constant VAR fitted after any centering.

    Returns
    -------
    LongRunFit
        The symmetric covariance matrix in name order, effective row count and applied divisor, optional
        equation-by-lag coefficient matrix and companion radius. Prewhitening drops one leading row and
        restores the long-run response after weighting the residuals. Gaps otherwise use exact calendar
        offsets. No positive semidefinite projection is applied.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Scores and periods are misaligned, bandwidth exceeds the available lags or prewhitening
        encounters gaps, rank loss or instability.
    RuntimeError
        The weighted covariance or inverse prewhitening adjustment exceeds finite range.

    Sources
    -------
    - Andrews (1991). Heteroskedasticity and Autocorrelation Consistent Covariance Matrix
      Estimation.
      https://personal.utdallas.edu/~d.sul/Econo2/andrews91.pdf
    - Andrews and Monahan (1992). An Improved Heteroskedasticity and Autocorrelation Consistent
      Covariance Matrix Estimator.
      https://doi.org/10.2307/2951574

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("long_run_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.long_run_covariance(spec)
    True
    """
    ...

def midas(spec: MidasSpec) -> MidasFit:
    """Estimate mixed-frequency distributed lags and recursive forecasts at one dated information cutoff.

    Parameters
    ----------
    spec : MidasSpec
        Supply integer cutoff and consecutive low-frequency periods with increasing anchor ordinals
        for the latest high-frequency observation. For each observed y, set available to its
        publication day. Omit both for forecasting. Drivers need a unique name, a positive lag count
        (lags), weight (unrestricted, almon, exponential_almon, beta or beta3), optional polynomial
        degree (default 2 for Almon families) and releases with high-frequency period, available day
        and finite value. All publication days and cutoff use the same integer calendar. Set ar to the
        nonnegative number of outcome lags. At every anchor, each driver must be visible by cutoff
        from anchor − lags + 1 through anchor. A positive lead (default 1) locates the most recent
        outcome lag, with anchors set explicitly at the intended horizon. Prediction level is a
        probability in (0,1), default 0.95.

    Returns
    -------
    MidasFit
        Estimated intercept, autoregressive coefficients, driver lag coefficients from newest to oldest,
        shape parameters, selected release days, residuals and recursive conditional forecasts in original
        outcome units. Unsupported lags, rank failures and gaps in the visible calendar fail the fit.
        Pointwise normal prediction intervals include linearized parameter and independent innovation
        uncertainty.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Releases are duplicated, visible lags are incomplete, polynomial degrees are infeasible or the
        design lacks rank.
    RuntimeError
        No starting shape converges or forecast uncertainty exceeds finite range.

    Sources
    -------
    - Ghysels, Sinko and Valkanov (2007). MIDAS Regressions: Further Results and New Directions.
      https://doi.org/10.1080/07474930600972467

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("midas_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.midas(spec)
    True
    """
    ...

def panel_causality(spec: PanelCausalitySpec) -> PanelCausalityFit:
    """Test heterogeneous Granger non-causality with Dumitrescu–Hurlin statistics.

    Parameters
    ----------
    spec : PanelCausalitySpec
        Supply panel with unique names in column order, finite values in observation rows and aligned
        integer entities and consecutive periods per issuer. Supply distinct cause and response labels
        and positive lags for both series. Each issuer needs more than five plus three times the lag
        count observations.

    Returns
    -------
    PanelCausalityFit
        Issuer-specific Wald statistics in increasing ID order, their mean, the finite-time standardized
        statistic and two-sided normal probability. The large-time statistic is available for balanced
        samples.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Issuer dates repeat or have gaps, labels coincide or are missing, or an issuer lacks enough
        rows for a nonsingular Wald test.
    RuntimeError
        A regression solve or standardized statistic fails numerically.

    Sources
    -------
    - Dumitrescu and Hurlin (2012). Testing for Granger non-causality in heterogeneous panels.
      https://doi.org/10.1016/j.econmod.2012.02.014

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("panel_causality_spec.schema.json"))["examples"][0]
    >>> "entities" in econ.panel_causality(spec)
    True
    """
    ...

def panel_cointegration(spec: PanelCointSpec) -> PanelCointFit:
    """Estimate panel long-run slopes or test for panel cointegration on a common time axis.

    Parameters
    ----------
    spec : PanelCointSpec
        Supply balanced units with finite equally spaced levels y and aligned regressor rows x in
        matching column order. Select mean_group or pooled with fmols, ccr or dols, or a pedroni, kao,
        westerlund or fisher_johansen test. Specify regression none, constant or trend, nonnegative
        difference lags and leads, kernel (bartlett, parzen, tukey_hanning or quadratic_spectral) and
        bandwidth in periods. Optional bootstrap specifies seed, replications and circular block
        length. Fisher requires bootstrap for rank-zero probabilities.

    Returns
    -------
    PanelCointFit
        Long-run slopes or named test statistics, individual contributions in input order, rejection tails,
        bootstrap settings and available probabilities. Panel bootstrap samples common time blocks. Fisher
        combines unit probabilities under cross-unit independence.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The panel is unbalanced, a design loses rank or bootstrap and test options conflict.
    RuntimeError
        Estimation or bootstrap calibration fails numerically.

    Sources
    -------
    - Pedroni (2004). Panel Cointegration: Asymptotic and Finite Sample Properties of Pooled Time
      Series Tests with an Application to the PPP Hypothesis.
      https://doi.org/10.1017/S0266466604203073
    - Westerlund (2007). Testing for Error Correction in Panel Data.
      https://doi.org/10.1111/j.1468-0084.2007.00477.x

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("panel_coint_spec.schema.json"))["examples"][0]
    >>> "slopes" in econ.panel_cointegration(spec)
    True
    """
    ...

def panel_roots(spec: PanelRootSpec) -> PanelRootFit:
    """Test unit roots or stationarity across a balanced panel with finite-sample simulation.

    Parameters
    ----------
    spec : PanelRootSpec
        Supply at least two unique series names, at least four consecutive ascending integer periods
        and finite levels by series then period. For N series and T dates, require factors below
        min(N, T - 1) and Moon–Perron bandwidth below T - 1. For CIPS with p lags, T - p - 1 must
        exceed 3 + 2p plus one column for a constant or two for a trend. Choose method llc, ips,
        breitung, fisher, hadri, cips, moon_perron or panic. Set regression to constant or trend, or
        none for zero-mean ADF combinations, LLC and Breitung. Moon–Perron and PANIC require
        constant. Set lags to a nonnegative fixed autoregressive augmentation order or Bartlett
        bandwidth for Hadri and Moon–Perron. Set factors to the positive number of common components
        below the innovation rank for Moon–Perron and PANIC, zero otherwise. Supply at least 19
        replications and an unsigned 32-bit seed for Gaussian null calibration. Excess work or
        insufficient support is rejected.

    Returns
    -------
    PanelRootFit
        Raw statistic and its components, effective dates, test direction, null, simulation calibration and
        upper or lower tail probability with a finite simulation floor. Hadri tests stationarity. PANIC tests
        idiosyncratic unit roots and reports separate factor diagnostics.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The panel has gaps or constant units, regression terms are unsupported or the factor count
        exceeds available rank.
    RuntimeError
        A simulated or observed root statistic cannot be standardized numerically.

    Sources
    -------
    - Levin, Lin and Chu (2002). Unit root tests in panel data: asymptotic and finite-sample
      properties.
      https://doi.org/10.1016/S0304-4076(01)00098-7
    - Im, Pesaran and Shin (2003). Testing for unit roots in heterogeneous panels.
      https://doi.org/10.1016/S0304-4076(03)00092-7
    - Breitung (2000). The local power of some unit root tests for panel data.
      https://doi.org/10.1016/S0731-9053(00)15006-6
    - Maddala and Wu (1999). A Comparative Study of Unit Root Tests with Panel Data and a New
      Simple Test.
      https://doi.org/10.1111/1468-0084.0610s1631
    - Hadri (2000). Testing for stationarity in heterogeneous panel data.
      https://doi.org/10.1111/1368-423X.00043
    - Pesaran (2007). A simple panel unit root test in the presence of cross-section dependence.
      https://doi.org/10.1002/jae.951
    - Moon and Perron (2004). Testing for a unit root in panels with dynamic factors.
      https://doi.org/10.1016/j.jeconom.2003.10.020
    - Bai and Ng (2004). A PANIC Attack on Unit Roots and Cointegration.
      https://doi.org/10.1111/j.1468-0262.2004.00528.x

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("panel_root_spec.schema.json"))["examples"][0]
    >>> "statistic" in econ.panel_roots(spec)
    True
    """
    ...

def panel_var(spec: PanelVarSpec) -> PanelVarFit:
    """Estimate a panel vector autoregression using equation-wise dynamic GMM.

    Parameters
    ----------
    spec : PanelVarSpec
        Supply panel with unique names in column order, finite values in observation rows and aligned
        integer entities and periods. Gaps restart history. Use transform fd for first differences or
        fod for forward orthogonal deviations. Enable system for extra level moments, collapse to pool
        dates, two_step for efficient weighting and windmeijer for two-step corrections. Supply models
        with positive lags and inclusive instrument windows min_lag through max_lag from two onward,
        selection aic, bic or hq, positive horizon and bootstrap as an array of complete issuer ID
        resamples or an empty array. More issuers than instruments are required. Multiple models
        require two-step weighting.

    Returns
    -------
    PanelVarFit
        Selected zero-based candidate index, scores, equation fits, instrument matrix, stability and Wald
        tests, Cholesky responses through the requested horizon and variance shares by step, response and
        shock. Bootstrap draws refit the selected model using complete issuers. Singular resamples fail the
        request.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The calendar, resample or instrument window is invalid, there are too few issuers or the shock
        covariance is singular.
    RuntimeError
        A candidate solve or bootstrap refit fails numerically.

    Sources
    -------
    - Andrews and Lu (2001). Consistent model and moment selection procedures for GMM estimation
      with application to dynamic panel data models.
      https://doi.org/10.1016/S0304-4076(00)00077-4

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("panel_var_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.panel_var(spec)
    True
    """
    ...

def periodogram_test(spec: PeriodogramTestSpec) -> PeriodogramTestFit:
    """Test a dominant periodic component and cumulative spectral departures from Gaussian white noise.

    Parameters
    ----------
    spec : PeriodogramTestSpec
        Supply at least five finite observations y and optional consecutive integer periods in chronological
        order. Both tests use the demeaned raw periodogram at strictly positive frequencies below Nyquist,
        without tapering or padding. Zero interior power fails.

    Returns
    -------
    PeriodogramTestFit
        Interior frequencies in cycles per observation, normalized cumulative power, first peak, Fisher g and
        its finite-sample upper tail. Includes both the cumulative deviation from the uniform frequency grid
        and the two-sided uniform empirical CDF distance, each with its own asymptotic bridge probability.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Dates have gaps, there are fewer than five observations or no power is resolved between zero
        and Nyquist.
    RuntimeError
        A Fourier sum or tail probability cannot be evaluated numerically.

    Sources
    -------
    - Fisher (1929). Tests of significance in harmonic analysis.
      https://doi.org/10.1098/rspa.1929.0151
    - SAS Institute. The SPECTRA Procedure, White Noise Test.
      https://support.sas.com/documentation/cdl/en/etsug/68148/HTML/default/etsug_spectra_details05.htm

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("periodogram_test_spec.schema.json"))["examples"][0]
    >>> "fisher_g" in econ.periodogram_test(spec)
    True
    """
    ...

def projections(spec: ProjectionStudySpec) -> ProjectionStudyFit:
    """Estimate dated local projections with horizon-specific support and joint inference.

    Parameters
    ----------
    spec : ProjectionStudySpec
        Supply rows with integer period, finite outcome and shock, and optional predetermined controls
        without a constant. Periods must be unique within each entity, or across all rows for a single
        series. Missing lag dates exclude that origin. Set unique nonnegative horizons, lags of both
        outcome and shock, cumulative for sums through each horizon, and fractional level in (0, 1).
        Use inference white, {hac: {bandwidth}} for one series or {driscoll_kraay: {bandwidth}} with
        aligned integer entities for fixed effects. Bandwidth is the maximum Bartlett lag in calendar
        periods, below the row count and common to all horizons. Use method linear, {iv: {grid}} with
        instrument on every row and ascending candidate effects, {joint_gmm: {instruments}} with
        nested instrument rows, {smooth: {knots, penalty}} with increasing interior horizon knots and
        positive second-difference penalty, {logistic: {states, midpoint, slope}} with aligned numeric
        states lagged once and positive slope, or {propensity: {augmented, probabilities}} with binary
        shocks and optional probabilities strictly between zero and one. Omit probabilities to
        estimate logit. Propensity is for one series. Omit row state.

    Returns
    -------
    ProjectionStudyFit
        Effects per shock unit or treatment contrasts, labels, original retained rows, uncertainty, joint
        covariance across supported responses, grid-based Anderson–Rubin sets for IV, and reasons for
        unavailable horizons. Intervals use normal critical values and condition on the supplied
        identification assumptions.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Keys repeat, rows are misaligned, inference conflicts with the sample structure or a required
        joint system is unidentified.
    RuntimeError
        A projection or joint covariance calculation exceeds finite range.

    Sources
    -------
    - Jordà (2005). Estimation and Inference of Impulse Responses by Local Projections.
      https://doi.org/10.1257/0002828053828518
    - Barnichon and Brownlees (2019). Impulse Response Estimation by Smooth Local Projections.
      https://doi.org/10.1162/rest_a_00778

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("projection_study_spec.schema.json"))["examples"][0]
    >>> "responses" in econ.projections(spec)
    True
    """
    ...

def quantile_var(spec: QuantileVarSpec) -> QuantileVarFit:
    """Fit recursive conditional quantile systems and trace structural unit shocks.

    Parameters
    ----------
    spec : QuantileVarSpec
        Supply distinct names in recursive order, finite values by equally spaced date and series, positive
        lags and horizon, and strictly increasing quantiles inside (0, 1). Each equation has an intercept and
        all lags plus the earlier contemporaneous series.

    Returns
    -------
    QuantileVarFit
        Equation-wise quantile regressions, crossing diagnostics and one path per quantile. Forecasts are
        recursive plug-in paths in outcome units. Responses are indexed by horizon from zero, response and
        one-unit structural shock in supplied order.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Quantiles are unordered or outside the open unit interval, the sample is too short or the
        design loses rank.
    RuntimeError
        A quantile optimization or structural solve fails, or a recursive path overflows.

    Sources
    -------
    - Koenker and Bassett (1978). Regression Quantiles.
      https://people.eecs.berkeley.edu/~jordan/sail/readings/koenker-bassett.pdf

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("quantile_var_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.quantile_var(spec)
    True
    """
    ...

def residual_cointegration(spec: ResidualCointSpec) -> ResidualCointFit:
    """Test a levels relationship using residuals, an unknown regime shift or parameter stability.

    Parameters
    ----------
    spec : ResidualCointSpec
        Supply complete equally spaced data with levels y and aligned regressor rows x. Choose test
        engle_granger, phillips_ouliaris, gregory_hansen with a shift model and trim fraction, hansen
        or park with a terminal polynomial degree. Regression is none, constant or trend. Set lags for
        residual ADF, kernel (bartlett, parzen, tukey_hanning or quadratic_spectral) and bandwidth in
        periods. Optional bootstrap uses a seed, replications and circular block length. Specify the
        shift model with constant regression.

    Returns
    -------
    ResidualCointFit
        Named statistics, rejection tails, fitted levels slopes and residuals, candidate break profiles and
        selected rows. Probabilities use the supplied bootstrap or a supported reference law and are absent
        for uncalibrated statistics. Hansen and Park test stability under cointegration.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The test and deterministic terms conflict, a break segment lacks rank or the covariance or
        bootstrap window is invalid.
    RuntimeError
        A test statistic or bootstrap fit fails numerically.

    Sources
    -------
    - Engle and Granger (1987). Co-Integration and Error Correction: Representation, Estimation,
      and Testing.
      https://doi.org/10.2307/1913236
    - Phillips and Ouliaris (1990). Asymptotic Properties of Residual Based Tests for
      Cointegration.
      https://doi.org/10.2307/2938339
    - Gregory and Hansen (1996). Residual-Based Tests for Cointegration in Models with Regime
      Shifts.
      https://doi.org/10.1016/0304-4076(69)41685-7

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("residual_coint_spec.schema.json"))["examples"][0]
    >>> "statistics" in econ.residual_cointegration(spec)
    True
    """
    ...

def separate(spec: SeparationSpec) -> SeparationFit:
    """Estimate an independent-shock decomposition of fitted VAR innovations.

    Parameters
    ----------
    spec : SeparationSpec
        Supply distinct names and flat row-major innovations in consecutive date by variable order, at least
        eight complete dates, two to five variables. Choose method fast_ica or jade, sobi with distinct
        positive lags, distance_covariance, hsic or cramer_von_mises, student with degrees above two per
        shock, skew_normal with a shape per shock, normal_mixture with first-component probabilities and
        second-to-first standard deviation ratios, pseudo_likelihood for logistic scores, higher_moments with
        order three or four and weighting, or lanne_luoto with weighting. GMM accepts identity or two_step.
        For parametric likelihoods set estimate within method to fit the supplied shapes as starting values
        (false fixes them). Optional covariance for likelihoods is hessian, outer_product or sandwich,
        default hessian except pseudo-likelihood defaults to sandwich. Set starts from 1 to 16 for
        deterministic rotations. The pooled covariance uses the sample size after centering.

    Returns
    -------
    SeparationFit
        Impact matrix by variable and shock, centered structural shocks by date and component, whitening and
        unmixing matrices, criterion, method-specific inference and diagnostics for each start. Signs and
        permutations are conventional. Reject singular innovations and fits without a converged start.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Innovations are incomplete or singular, dimensions are unsupported or method settings are
        incompatible.
    RuntimeError
        Whitening fails numerically or no starting rotation converges.

    Sources
    -------
    - Cardoso and Souloumiac (1993). Blind beamforming for non-Gaussian signals.
      https://doi.org/10.1049/ip-f-2.1993.0054
    - Hyvärinen (1999). Fast and robust fixed-point algorithms for independent component
      analysis.
      https://doi.org/10.1109/72.761722
    - Lanne and Luoto (2021). GMM Estimation of Non-Gaussian Structural Vector Autoregression.
      https://doi.org/10.1080/07350015.2019.1629940

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("separation_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.separate(spec)
    True
    """
    ...

def shock_tests(spec: ShockTestsSpec) -> ShockTestsFit:
    """Test structural shock independence and screen marginal Gaussianity.

    Parameters
    ----------
    spec : ShockTestsSpec
        Supply distinct component names, finite flat date-major shocks for at least eight observations and
        two to five components, positive permutations up to 10000, unsigned 32-bit seed for reproducible
        independent column permutations and level strictly between zero and one. Input rows must be
        exchangeable under the independence null.

    Returns
    -------
    ShockTestsFit
        Joint permutation tests for distance covariance, Gaussian-kernel independence and empirical
        distribution discrepancies, pairwise statistics, marginal Jarque–Bera tests and number of Gaussian
        nulls retained by Holm correction. Diagnostics condition on the supplied shocks without refitting the
        identification step.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The shock matrix is incomplete or contains constant components, or the permutation count or
        test level is invalid.
    RuntimeError
        A standardized component or dependence statistic cannot be evaluated numerically.

    Sources
    -------
    - Pfister, Bühlmann, Schölkopf and Peters (2018). Kernel-based tests for joint independence.
      https://doi.org/10.1111/rssb.12235

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("shock_tests_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.shock_tests(spec)
    True
    """
    ...

class _EstimatedRows(TypedDict):
    """Observed series and optional consecutive period labels in estimation order."""

    values: MatrixInput
    periods: NotRequired[list[int] | None]

class _EstimatedSource(TypedDict):
    """Estimated shock source with an observation matrix."""

    estimated: _EstimatedRows

class _ShockRows(TypedDict):
    """ShockSpec with a two-dimensional history in the estimated source."""

    spec: VarSpec
    source: _EstimatedSource
    method: IdentificationMethod
    bands: NotRequired[list[list[float]]]
    cumulative: NotRequired[bool]
    events: NotRequired[list[int]]
    inference: NotRequired[ShockInference | None]
    scales: NotRequired[list[ShockScale]]

def shocks(spec: ShockSpec | _ShockRows) -> ShockFit:
    """Compute structural and generalized VAR impulse responses, variance shares and historical contributions.

    Parameters
    ----------
    spec : ShockSpec or dictionary with an estimated observation matrix
        Supply the nested spec with ordered series names, positive lags, intercept flag and positive
        horizon H. For estimation pass ``source["estimated"]["values"]`` as chronological
        nested rows, a two-dimensional numeric array, a DataFrame or the flat row-major wire list.
        Match the column count and any series labels to ``spec.names`` in order. Supply optional
        consecutive integer periods separately. For a fixed source give equation-major coefficients (constant first then lag by
        series), row-major innovation covariance and optional history. Fixed history supplies
        conditioning rows, dates and innovations with optional additive deterministic inputs. Optional
        events select unique observed innovation dates for separate attribution. Omit events and bands
        for no event or spectral breakdown. Supply method as in identify. Narrative dates refer to
        innovation periods. Estimated data default to zero-based input rows, including the
        conditioning window. Optional scales target a specified nonzero contemporaneous response per
        shock. Enable cumulative to sum responses through each horizon. The default gives individual
        responses. Bands are optional [lower, upper] angular frequency pairs within zero to pi radians
        per period. Inference on estimated systems accepts theoretical with level for Cholesky or
        bootstrap with level, draws, seed, resampling (iid, wild or block with length) and optional
        Kilian pilot count.

    Returns
    -------
    ShockFit
        Flat horizon by response by shock arrays from impact through H for impulse responses and one through
        H for variance shares. FEVD always uses standard-deviation shocks before response scaling or
        accumulation. Raw and row-normalized generalized shares are separate. Frequency results split H-step
        errors by band. History gives date-major initial, deterministic and shock components in original
        units. Pointwise inference reidentifies refits and cumulates within each draw.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        History and dates disagree, impact normalization is unresolved or the identification and
        inference settings conflict.
    RuntimeError
        Historical reconstruction fails, responses overflow or too few bootstrap refits are
        identified.

    Sources
    -------
    - Pesaran and Shin (1998). Generalized impulse response analysis in linear multivariate
      models.
      https://doi.org/10.1016/S0165-1765%2897%2900214-0
    - Baruník and Křehlík (2017 revision). Measuring the frequency dynamics of financial
      connectedness and systemic risk.
      https://arxiv.org/abs/1507.01729

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("shock_spec.schema.json"))["examples"][0]
    >>> "responses" in econ.shocks(spec)
    True
    """
    ...

def stability(spec: StabilitySpec) -> StabilityFit:
    """Test regression stability and date multiple shifts with finite-sample conditional confidence sets.

    Parameters
    ----------
    spec : StabilitySpec
        Supply data as a breaks specification with chronological finite y, observation-major x, slope names,
        consecutive periods, nondecreasing first-release days and inclusive as_of day since the Unix epoch. A
        constant is fitted. Choose min_segment greater than the coefficient count, positive max_breaks, alpha
        in (0,1), at least two Gaussian replications and an unsigned 32-bit seed. Optional known_period names
        the first new period for a fixed-date Chow test. Optional confidence_breaks fixes the number of
        changes for confidence sets, defaulting to the BIC count. Optional factors supplies a dynamic factor
        specification with matching monthly grid and vintage to append smoothed factors as changing loadings.
        Use a separate response series, since inference conditions on the fitted factors.

    Returns
    -------
    StabilityFit
        First periods of new regimes, BIC path, recursive CUSUM and squared paths, upper-tail Andrews and
        score scans, optional fixed-date Chow, and conservative projected date sets conditional on a fixed
        break count. Simulated probabilities assume independent Gaussian errors of common variance and fixed
        regressors. Factor estimates use the entire vintage and suppress historical alarms.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Trimming leaves insufficient rows, dates have gaps, a segment loses rank or factor dates and
        vintage differ from the sample.
    RuntimeError
        A recursive residual, break statistic or simulated score exceeds finite range.

    Sources
    -------
    - Andrews (1993). Tests for Parameter Instability and Structural Change With Unknown Change
      Point.
      https://doi.org/10.2307/2951764
    - Bai and Perron (2003). Computation and Analysis of Multiple Structural Change Models.
      https://doi.org/10.1002/jae.659

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("stability_spec.schema.json"))["examples"][0]
    >>> "fit" in econ.stability(spec)
    True
    """
    ...

def structural_projection(spec: StructuralProjectionSpec) -> StructuralProjectionFit:
    """Fit a multi-shock local projection system and decompose forecasts and history.

    Parameters
    ----------
    spec : StructuralProjectionSpec
        Supply finite rectangular data in evenly spaced chronological rows and unique column names,
        positive lags, nonnegative max_horizon including impact, Bartlett bandwidth in periods and
        fractional level in (0, 1). Optional shocks are aligned rows after lag trimming, one shock per
        series. Omit them for recursive VAR innovations in names order. Optional scenario rows contain
        shocks for steps one through max_horizon plus one. Omit scenario to retain direct forecasts.
        An explicit zero path still applies the response convolution and can yield an absent scenario
        forecast if a required impulse is unavailable. The first historical shock row aligns with
        data[lags]. Scenario shocks use the same units and column order. The name "intercept" is
        reserved.

    Returns
    -------
    StructuralProjectionFit
        Horizon-major impulse matrices in response by shock order with conditional HAC uncertainty, direct
        forecasts in original units, historical contributions and unexplained remainder, and raw and
        delete-one bias-corrected forecast error variance shares. Unsupported horizons carry reasons. The
        correction is unconstrained.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Shock or scenario rows are misaligned, a lag or inference setting is invalid or the recursive
        system is singular.
    RuntimeError
        Historical contributions or scenario forecasts overflow during accumulation.

    Sources
    -------
    - Gorodnichenko and Lee (2020). Forecast Error Variance Decompositions with Local
      Projections.
      https://doi.org/10.1080/07350015.2019.1610661

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("structural_projection_spec.schema.json"))["examples"][0]
    >>> "names" in econ.structural_projection(spec)
    True
    """
    ...

def summarize_shocks(spec: ShockSummarySpec) -> ShockSummaryFit:
    """Summarize equally weighted posterior rotations and robust posterior mean bounds.

    Parameters
    ----------
    spec : ShockSummarySpec
        Supply draws grouped by reduced-form posterior draw, with an equal positive number of admissible
        rotations per group. Each responses row is one complete impulse path flattened in the same position
        order. Give a matching vector of comparable finite structural log_density values per group and level
        strictly between zero and one.

    Returns
    -------
    ShockSummaryFit
        Coordinatewise posterior mean bounds across admissible selections, Fry–Pagan standardized
        median target, Inoue–Kilian highest-density joint mode and envelope of the highest-density
        mass. All summary paths use the input coordinate order. Each selected index gives the
        zero-based posterior group and rotation within that group. Conditional on supplied posterior
        draws and their structural density measure.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Groups are empty or unequal, path or density lengths disagree or the credible mass is outside
        the open unit interval.
    RuntimeError
        A posterior summary cannot be resolved numerically.

    Sources
    -------
    - Fry and Pagan (2011). Sign Restrictions in Structural Vector Autoregressions: A Critical
      Review.
      https://doi.org/10.1257/jel.49.4.938
    - Inoue and Kilian (2013). Inference on impulse response functions in structural VAR models.
      https://doi.org/10.1016/j.jeconom.2013.02.009

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("shock_summary_spec.schema.json"))["examples"][0]
    >>> "mean_lower" in econ.summarize_shocks(spec)
    True
    """
    ...

def svarma(spec: SvarmaSpec) -> SvarmaFit:
    """Compare strong structural VARMA representations across reciprocal moving-average roots.

    Parameters
    ----------
    spec : SvarmaSpec
        Supply y as complete centered time rows by variable, ar and ma as lag-ordered square matrices, and
        impact as the nonsingular contemporaneous loading of independent unit-variance shocks. Use an empty
        ar list for a VMA and at least one ma lag. Set method.kind to filter for fixed coefficients,
        two_stage_gmm with positive first_stage_lags for a long-AR pilot followed by 2SLS and
        identity-weighted shock GMM, or maximum_likelihood or pseudo_likelihood for Student or logistic
        objective fitting. All estimators use bounded BFGS (32 parameters, 300 updates). Provide
        degrees_of_freedom above two, root_tolerance in (0,1), positive max_regimes and nonnegative trim rows
        per endpoint. Unit roots, infeasible dimensions, singular factors and failed optimization raise
        errors.

    Returns
    -------
    SvarmaFit
        Regimes enumerate ordered real Schur blocks, preserving conjugate pairs. Each contains AR and MA
        matrices, impact, innovation covariance and autocovariances of the AR-filtered observations,
        two-sided shocks after trimming, root moduli and boundary-adjusted log likelihood. Selected is the
        zero-based minimum objective index. Gaussian data cannot generally identify the regime. Shocks have
        zero initial stable and terminal explosive states. Likelihood uses the large-sample Jacobian.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Lag matrices are misaligned, the AR system is unstable, a root lies too close to unity or the
        regime budget is insufficient.
    RuntimeError
        Schur decomposition, two-sided filtering or optimization fails for a candidate regime.

    Sources
    -------
    - Gouriéroux, Monfort and Renne (2020). Identification and Estimation in Non-Fundamental
      Structural VARMA Models.
      https://doi.org/10.1093/restud/rdz028

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("svarma_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.svarma(spec)
    True
    """
    ...

def svec(spec: SvecSpec) -> SvecFit:
    """Identify permanent and transitory innovations from a fitted cointegrated system.

    Parameters
    ----------
    spec : SvecSpec
        Provide system as a full VecmSystemSpec with stable transitory roots. Choose method kpsw for
        ordered long-run responses, gonzalo_ng for ordered common-trend and spread innovations or
        custom with a nonempty list of zeros and an unsigned 32-bit seed. Each zero specifies a
        zero-based equation, zero-based shock and long_run flag. The first series count minus rank
        shocks are permanent. The system horizon includes responses from impact through that horizon.

    Returns
    -------
    SvecFit
        The fitted system, permanent shock count, impact and long-run effects by response and shock, history
        with recovered shocks, initial conditions, deterministic terms, contributions by shock and
        reconstructed levels on row-major dates starting at zero after the lag window, level responses at
        horizons zero through H and variance shares at horizons one through H by response and shock. Custom
        identification reports one admissible seeded rotation and rejects conflicting restrictions.
        Pass the original series order to ``finstack_quant.reporting.tables.forecast_grid(result,
        names=spec["system"]["names"])`` for a labelled forecast path.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Transitory dynamics are unstable, an exclusion conflicts with the system or trend and shock
        transformations are singular.
    RuntimeError
        A structural decomposition fails numerically or a response path overflows.

    Sources
    -------
    - King, Plosser, Stock and Watson (1987). Stochastic Trends and Economic Fluctuations.
      https://www.nber.org/papers/w2229
    - Gonzalo and Ng (2001). A Systematic Framework for Analyzing the Dynamic Effects of
      Permanent and Transitory Shocks.
      https://www.columbia.edu/~sn2294/pub/jedc01.pdf

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("svec_spec.schema.json"))["examples"][0]
    >>> "permanent" in econ.svec(spec)
    True
    """
    ...

def transfer(spec: TransferSpec) -> TransferFit:
    """Evaluate a stable linear filter and its output spectrum under white noise.

    Parameters
    ----------
    spec : TransferSpec
        Supply a nonempty numerator starting at lag zero and ar coefficients from lag one, using
        output minus lagged output on the left. An empty ar array specifies a finite filter. Set
        variance to the positive finite white noise variance in squared input units and frequency to a
        nonempty, strictly increasing grid in cycles per observation in [0, 0.5]. Unstable
        denominators and unresolved poles are rejected.

    Returns
    -------
    TransferFit
        The requested frequencies, real and imaginary response, gain, phase in radians and two-sided
        density in squared output units per cycle per observation. Phase is None at response zeros.
        The companion radius measures stability.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The numerator is empty, input variance is nonpositive, the frequency grid is invalid or the
        feedback polynomial is unstable.
    RuntimeError
        A pole is unresolved or gain or spectral density exceeds numerical range.

    Sources
    -------
    - Brockwell and Davis (2016). Introduction to Time Series and Forecasting.
      https://doi.org/10.1007/978-3-319-29854-2

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("transfer_spec.schema.json"))["examples"][0]
    >>> "frequency" in econ.transfer(spec)
    True
    """
    ...

def unit_root(spec: RootSpec) -> RootFit:
    """Test level or trend stationarity, ordinary and seasonal unit roots, or roots with unknown breaks using reproducible finite-sample simulation.

    Parameters
    ----------
    spec : RootSpec
        Supply at least four finite observations y in chronological level units and optional consecutive
        signed 32-bit periods (default zero-based). Select method adf, kpss, phillips_perron, df_gls, ers,
        ng_perron, hegy, zivot_andrews, two_break_adf, minimum_lm, fourier_adf or fourier_kpss. Set
        regression to constant or trend, or none for ADF, PP and HEGY. Break ADF and minimum LM require
        trend. Supply lags (fixed by default, or maximum for optional lag_search aic or bic), zero for PP and
        stationary-null methods. Supply bandwidth in periods only for PP and KPSS variants (Bartlett). For
        HEGY supply season from 2 to 12 with optional seasonal_dummies (default false, requires an
        intercept). For minimum LM supply breaks from 0 to 2. For positive break counts supply shift level,
        slope or both and optional trim fraction (default 0.15, rounded up, at least maximum lags plus three
        periods). For Fourier methods set frequency in cycles per sample or max_frequency for integer
        residual-sum-of-squares search from one, below the Nyquist frequency. Lag search compares orders on a
        common window, before break and Fourier searches. Supply positive simulations, unsigned 32-bit seed
        and significance level as a fraction strictly between zero and one with at least one attainable
        rejection rank.

    Returns
    -------
    RootFit
        Null, effective period range, deterministic and lag settings and common-window scores relative to the
        minimum, selected frequencies and break dates, ordered statistics with rejection tails, simulated
        critical values, plus-one probabilities and separate decisions. Fourier methods also report the joint
        F statistic for excluding the selected sine and cosine. Simulations replay all searches with
        independent Gaussian innovations under a stationary, random-walk or seasonal random-walk null.
        Probabilities have resolution one over simulations plus one and are marginal for multiple statistics.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Dates have gaps, method options conflict, trimming or lag orders leave too few rows or the
        significance level is unattainable.
    RuntimeError
        An observed or simulated test statistic or lag score cannot be resolved numerically.

    Sources
    -------
    - Dickey and Fuller (1979). Distribution of the Estimators for Autoregressive Time Series
      with a Unit Root.
      https://doi.org/10.1080/01621459.1979.10482531
    - Kwiatkowski, Phillips, Schmidt and Shin (1992). Testing the Null Hypothesis of Stationarity
      Against the Alternative of a Unit Root.
      https://doi.org/10.1016/0304-4076(92)90104-Y
    - Hylleberg, Engle, Granger and Yoo (1990). Seasonal Integration and Cointegration.
      https://doi.org/10.1016/0304-4076(90)90080-D

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("root_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.unit_root(spec)
    True
    """
    ...

class _VarAnalysisRows(TypedDict):
    """VarAnalysisSpec accepting a matrix in place of the flattened observation history."""

    model: VarSpec
    x: MatrixInput
    diagnostic_lags: int
    bootstrap: NotRequired[VarBootstrapSpec | None]
    conditions: NotRequired[VarConditions | None]

def var_analysis(spec: VarAnalysisSpec | _VarAnalysisRows) -> VarAnalysisFit:
    """Estimate an unrestricted VAR with system diagnostics and optional predictive paths.

    Parameters
    ----------
    spec : VarAnalysisSpec or dictionary with an observation matrix
        Supply ``x`` as nested rows, a two-dimensional numeric array, a DataFrame or the flat
        row-major wire list. Use consecutive periods, oldest first, with one column per series.
        Named columns must match ``model.names`` in order. In model set positive lags, intercept and positive horizon.
        Set diagnostic_lags above the model order and below the residual row count. Optional bootstrap
        takes pilot (at least two bias refits), level (central coverage between zero and one) and
        simulation with seed (unsigned 32-bit), replications (at least two) and retain_draws (default
        false). Optional conditions specifies restrictions on the stacked forecast in step then series
        order. Each weights vector has horizon times series count entries. Set lower or upper in
        weighted outcome units, or both equal for an exact target. Optional conditions.simulation uses
        the same fields and is required for ranges. Range replications count attempts.

    Returns
    -------
    VarAnalysisFit
        OLS fit and common-window lag scores, Gaussian likelihood, corrected innovation covariance, companion
        roots, residual diagnostics and requested paths. Bootstrap uses centered joint innovations and
        bias-corrected refits. Conditions use fixed fitted coefficients and Gaussian shocks. Paths follow
        step then series order and report accepted simulations. Infeasible targets and exhausted simulation
        budgets raise errors. Use ``finstack_quant.reporting.tables.forecast_grid(result)``
        for the unrestricted forecast path by step and series.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        The sample is singular, diagnostic lags are infeasible, restrictions conflict or the requested
        bootstrap requires a stable system.
    RuntimeError
        Bias correction fails, the long-run response is singular or too few conditional draws are
        accepted.

    Sources
    -------
    - Lütkepohl (2005). New Introduction to Multiple Time Series Analysis.
      https://doi.org/10.1007/978-3-540-27752-1
    - Kilian (1998). Small-Sample Confidence Intervals for Impulse Response Functions.
      https://doi.org/10.1162/003465398557465
    - Waggoner and Zha (1999). Conditional Forecasts in Dynamic Multivariate Models.
      https://doi.org/10.1162/003465399558508

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("var_analysis_spec.schema.json"))["examples"][0]
    >>> "residual_df" in econ.var_analysis(spec)
    True
    """
    ...

def variance_shifts(spec: VarianceShiftSpec) -> VarianceShiftFit:
    """Identify structural shock directions from changes in innovation variances.

    Parameters
    ----------
    spec : VarianceShiftSpec
        Supply distinct names and finite flat date-major innovations for at least eight consecutive
        dates and two to five variables. Set method to a single-key object. Use external with
        zero-based regimes (2 to 32 codes, each observed on at least as many dates as there are
        variables), smooth with transition, center and positive slope, profiles with date-by-regime
        weights summing to one per row, or volatility with date-by-instrument log variance paths. For
        an aligned indicator, use markov for a two-state Gaussian fit, garch with a GarchSpec in
        model, or stochastic for nonzero observations with persistence in (−1, 1) and positive
        innovation_variance. Use lewis with distinct positive lags, each leaving at least two pairs.
        Set tolerance in (0, 1) for relative profile separation.

    Returns
    -------
    VarianceShiftFit
        Estimated proxy paths in drivers where applicable, pooled unit-variance structural shocks, impact and
        whitening matrices, joint diagonalization residual, per-component moment profiles, pairwise
        separation diagnostics and an identified flag. Equal variance profiles leave directions unresolved.
        Gaussian variance-ratio tests apply to external regimes only.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Innovation covariance is singular, regimes or instrument rows are misaligned or the lag list
        is invalid.
    RuntimeError
        The volatility fit or joint rotation fails to converge.

    Sources
    -------
    - Rigobon (2003). Identification Through Heteroskedasticity.
      https://ideas.repec.org/a/tpr/restat/v85y2003i4p777-792.html
    - Lewis (2021). Identifying Shocks via Time-Varying Volatility.
      https://doi.org/10.1093/restud/rdab009

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("variance_shift_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.variance_shifts(spec)
    True
    """
    ...

def variance_tests(spec: VarianceTestsSpec) -> VarianceTestsFit:
    """Test random-walk scaling jointly and by horizon using Lo–MacKinlay, Chow–Denning and Wright statistics.

    Parameters
    ----------
    spec : VarianceTestsSpec
        Supply consecutive finite levels y, first as the initial signed 32-bit integer period (default zero),
        distinct integer horizons from two through len(y) - 2, a nonnegative integer seed through 2^53 - 1
        and at least two replications. Use log levels for log increments. The critical probability level
        defaults to 0.95 and must lie in (0, replications / (replications + 1)]. Optionally choose wild
        normal or rademacher for Kim wild-bootstrap inference on the robust variance ratios. Without wild
        only Wright uses simulation. Constant increments, undefined robust variances and excessive work are
        rejected.

    Returns
    -------
    VarianceTestsFit
        Ordered overlapping debiased variance ratios with homoskedastic and robust two-sided normal tests,
        both Chow–Denning maximum absolute tests with Sidak calibration, and Wright rank, normal-score and
        sign tests. Simulated absolute-statistic probabilities use inclusive add-one tails. Rank permutations
        condition on observed ties. Optional wild results include joint and horizon-specific tests.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        A horizon is out of range, the seed or dates are unsafe, variance is degenerate or the
        bootstrap exceeds the work limit.
    RuntimeError
        A wild bootstrap path fails or a statistic cannot be resolved numerically.

    Sources
    -------
    - Lo and MacKinlay (1987). Stock Market Prices Do Not Follow Random Walks: Evidence From a
      Simple Specification Test.
      https://www.nber.org/papers/w2168
    - Chow and Denning (1993). A Simple Multiple Variance Ratio Test.
      https://doi.org/10.1016/0304-4076(93)90051-6
    - Wright (2000). Alternative Variance-Ratio Tests Using Ranks and Signs.
      https://doi.org/10.1080/07350015.2000.10524842
    - Kim (2006). Wild Bootstrapping Variance Ratio Tests.
      https://doi.org/10.1016/j.econlet.2006.01.007

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("variance_tests_spec.schema.json"))["examples"][0]
    >>> "n_obs" in econ.variance_tests(spec)
    True
    """
    ...

def vecm_system(spec: VecmSystemSpec) -> VecmSystemFit:
    """Fit a Gaussian Johansen system with rank selection, subspace restrictions and forecasts.

    Parameters
    ----------
    spec : VecmSystemSpec
        Supply levels as finite consecutive rows in names order for two through twelve series (at most eleven
        with restricted deterministic terms), positive levels order lags and nonnegative forecast horizon.
        Case is none, restricted_constant, constant, restricted_trend or trend. Choose rank by trace or
        max_eigen at five percent or use fixed with rank from zero to the series count. Optional
        normalization names one distinct pivot per relation. Optional alpha_basis and beta_basis are
        full-column-rank row matrices spanning the allowed adjustment and cointegration spaces. The beta
        basis includes a final row for a restricted deterministic term.

    Returns
    -------
    VecmSystemFit
        Rank statistics, estimated rank, adjustment and cointegration columns, invariant level product,
        restriction and weak-exogeneity likelihood ratios, conditional Granger tests, level coefficients and
        forecasts. Innovations use the maximum-likelihood divisor. Unstable transitory dynamics withhold
        forecasts.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains a value that cannot be serialized.
    ValueError
        Levels are malformed, a system or restriction block lacks rank, normalization is singular or
        roots tie at the requested rank boundary.
    RuntimeError
        The canonical directions or orthogonal basis cannot be recovered numerically.

    Sources
    -------
    - Johansen (1991). Estimation and Hypothesis Testing of Cointegration Vectors in Gaussian
      Vector Autoregressive Models.
      https://doi.org/10.2307/2938278
    - MacKinnon, Haug and Michelis (1999). Numerical Distribution Functions of Likelihood Ratio
      Tests for Cointegration.
      https://doi.org/10.1002/%28SICI%291099-1255%28199909/10%2914%3A5%3C563%3A%3AAID-JAE530%3E3.0.CO%3B2-R
    - Osterwald-Lenum (1992). A Note with Quantiles of the Asymptotic Distribution of the Maximum
      Likelihood Cointegration Rank Test Statistics.
      https://doi.org/10.1111/j.1468-0084.1992.tb00013.x

    docs/REFERENCES.md#trend-extraction-and-spectral-estimates

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("vecm_system_spec.schema.json"))["examples"][0]
    >>> "rank" in econ.vecm_system(spec)
    True
    """
    ...
