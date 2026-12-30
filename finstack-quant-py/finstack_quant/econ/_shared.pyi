"""Prepare labelled samples, reproduce studies and publish results with shared.rs.

>>> import json
>>> from finstack_quant import econ
>>> spec = json.loads(econ.schema.get("preparation_spec.schema.json"))["examples"][0]
>>> prepared = econ.prepare_sample(spec)
>>> econ.prepared_table(prepared).num_rows
3
"""

from __future__ import annotations
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import ExhibitFitPlots, ReportFitPlots
from finstack_quant._wire.econ import (
    BoundedRegressionFit,
    BoundedRegressionSpec,
    CitationFit,
    CitationSpec,
    DatasetFit,
    DatasetSpec,
    ExhibitPanel,
    ExhibitSpec,
    ExpectationFit,
    ExpectationSpec,
    GeneratorBatchFit,
    GeneratorBatchSpec,
    GeneratorFit,
    GeneratorSpec,
    MatrixDiagnosticsFit,
    MatrixDiagnosticsSpec,
    PreparationFit,
    PreparationSpec,
    ReportBand,
    ReportedCoefficient,
    ReportedPrediction,
    ReportSpec,
    RestorationFit,
    RestorationSpec,
    StudyArchiveFit,
    StudyArchiveSpec,
)

class ExhibitFit(_FactoryOnly):
    """Validated panels with labelled series, ranges and publication credits.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("exhibit_spec.schema.json"))["examples"][0]
    >>> fit = econ.exhibit(spec)
    >>> [panel["label"] for panel in fit.panels]
    ['Prices', 'Output']
    >>> isinstance(fit, econ.ExhibitFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize all panels and the original source credit.

        Returns
        -------
        str
            Compact JSON for the exhibit_fit schema, including missing coordinates.

        Raises
        ------
        ValueError
            The result cannot be represented in JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ExhibitFit:
        """Restore an exhibit and validate its labels, ranges and interval endpoints.

        Parameters
        ----------
        json : str
            An exhibit_fit JSON document in the layout emitted by to_json.

        Returns
        -------
        ExhibitFit
            A typed result with the original panel order and display units.

        Raises
        ------
        TypeError
            The argument is not a JSON string.
        ValueError
            The JSON is malformed or the panels and coordinates are inconsistent.

        Examples
        --------
        >>> import json
        >>> from finstack_quant import econ
        >>> record = json.loads(econ.schema.get("exhibit_fit.schema.json"))["examples"][0]
        >>> fit = econ.ExhibitFit.from_json(json.dumps(record))
        >>> fit.x_unit
        'quarters'
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the validating restoration callable and JSON arguments for pickle."""
        ...

    @property
    def model(self) -> str:
        """Model family recorded by the exhibit source.

        Returns
        -------
        str
            The model identifier supplied by the native preparation step.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def panels(self) -> list[ExhibitPanel]:
        """Ordered panels with native coordinates and uncertainty bands.

        Returns
        -------
        list[ExhibitPanel]
            A fresh list of panel dictionaries. Missing points and endpoints remain None.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def shared_x(self) -> bool:
        """Indicate whether the horizontal range spans every panel.

        Returns
        -------
        bool
            True when the engine supplied common horizontal limits.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def shared_y(self) -> bool:
        """Indicate whether panels use the same vertical scale.

        Returns
        -------
        bool
            True when the vertical limits and units are shared.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def source(self) -> str:
        """Identify the data or study behind this exhibit.

        Returns
        -------
        str
            The original attribution as plain text.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def title(self) -> str:
        """Read the caption of the complete exhibit.

        Returns
        -------
        str
            The original title without presentation markup or escaping.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def view(self) -> str:
        """Identify the selected view within the source model.

        Returns
        -------
        str
            The name of the result view used to extract coordinates.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def x_label(self) -> str:
        """Describe the horizontal coordinate in each panel.

        Returns
        -------
        str
            The display name of the horizontal axis.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def x_unit(self) -> str:
        """Identify the units for coordinates and annotation locations.

        Returns
        -------
        str
            The unit of the horizontal axis, such as quarters.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> ExhibitFitPlots:
        """Render the prepared panels with their intervals and annotations.

        Returns
        -------
        ExhibitFitPlots
            A bound plotting helper. Call it to draw a Matplotlib figure.

        Notes
        -----
        This accessor does not raise.
        """
        ...

class ReportFit(_FactoryOnly):
    """Inspect an immutable fitted-model report and plot its full-precision estimates.

    Print the report for a text summary. Use to_arrow for coefficients
    and to_prediction_table for prediction rows in Arrow format.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("report_spec.schema.json"))["examples"][0]
    >>> result = econ.report(spec)
    >>> result.terms
    ['x', 'intercept']
    >>> str(result) == result.text
    True
    """

    def __repr__(self) -> str: ...
    def __str__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize numerical results and presentation fields together.

        Returns
        -------
        str
            A report_fit JSON document retaining the original numerical precision.

        Raises
        ------
        ValueError
            The result cannot be represented in JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ReportFit:
        """Restore the report after checking table and sample consistency.

        Parameters
        ----------
        json : str
            Complete report_fit JSON as emitted by to_json. Validation does not
            authenticate the saved HTML or LaTeX. Only render trusted documents.

        Returns
        -------
        ReportFit
            A report with the saved coefficient order, diagnostics and predictions.

        Raises
        ------
        TypeError
            The argument is not a JSON string.
        ValueError
            JSON, sample dimensions, coverage or table rows are invalid.

        Examples
        --------
        >>> import json
        >>> from finstack_quant import econ
        >>> spec = json.loads(econ.schema.get("report_spec.schema.json"))["examples"][0]
        >>> fit = econ.report(spec)
        >>> econ.ReportFit.from_json(fit.to_json()) == fit
        True
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the validating restoration callable and JSON arguments for pickle."""
        ...

    @property
    def aic(self) -> float | None:
        """Akaike information criterion.

        Returns
        -------
        float or None
            Penalizes the fitted log likelihood by the parameter count. Returns None when
            either is unavailable. Compare values only for comparable samples and likelihoods.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def bic(self) -> float | None:
        """Schwarz information criterion.

        Returns
        -------
        float or None
            Uses a log sample-size penalty per fitted parameter. Returns None when the
            model does not supply a comparable likelihood and parameter count.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def coefficient_band(self) -> ReportBand:
        """Interpretation of the coefficient intervals.

        Returns
        -------
        ReportBand
            Confidence limits describe sampling uncertainty, credible limits posterior
            uncertainty, and percentile limits stored bootstrap quantiles. Unavailable
            indicates point estimates alone.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def coefficients(self) -> list[ReportedCoefficient]:
        """Estimates, tests and intervals by equation.

        Returns
        -------
        list[ReportedCoefficient]
            Rows follow the requested term order and preserve unavailable statistics as None.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def critical(self) -> float | None:
        """Two-sided critical value for coefficient inference.

        Returns
        -------
        float or None
            Common quantile when available, otherwise None. For a posterior Student t
            interval, the scale can differ from the reported standard deviation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def csv(self) -> str:
        """Full-precision coefficient table with column names.

        Returns
        -------
        str
            CSV with a header and blank fields for unavailable quantities. Labels retain
            their original text. Import untrusted labels as text in spreadsheets.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def cutoff(self) -> float | None:
        """Threshold used to determine numerical rank.

        Returns
        -------
        float or None
            Singular-value threshold used in the design rank test, or None when unavailable.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def design(self) -> list[float] | None:
        """Retained predictors in row-major order.

        Returns
        -------
        list[float] or None
            Each of n_obs rows contains one value per term in display order. Includes
            explicit constants, observed treatment for IV and component scores for PCA.
            Excludes absorbed effects. Returns None when the design is unavailable.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def equations(self) -> list[str]:
        """Outcome labels in model order.

        Returns
        -------
        list[str]
            One label for each equation represented in the coefficient table.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def fitted(self) -> list[float] | None:
        """In-sample model estimates on retained rows.

        Returns
        -------
        list[float] or None
            Row-major values by equation, including absorbed effects for panels, conditional
            variances for GARCH and reconstructions for PCA. Linear state signals use full-sample
            smoothing without measurement shocks. Basic Kalman reports return None.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def horizon(self) -> int:
        """Forecast length in model periods.

        Returns
        -------
        int
            Zero for cross-sectional models, even when new rows are supplied.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def html(self) -> str:
        """HTML presentation of the report.

        Returns
        -------
        str
            Generated labels are escaped. Only embed restored markup from a trusted source.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def latex(self) -> str:
        """LaTeX presentation of the report.

        Returns
        -------
        str
            Tabular environments with rounded estimates. Only compile trusted documents.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def level(self) -> float:
        """Resolved two-sided coverage probability.

        Returns
        -------
        float
            Fraction between zero and one, applicable to the available bands.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def log(self) -> list[str]:
        """Diagnostic messages requested for this call.

        Returns
        -------
        list[str]
            Sample size, term count and coverage summary followed by warnings in report
            order. Empty when logging is disabled.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def log_likelihood(self) -> float | None:
        """Log likelihood on the estimation sample.

        Returns
        -------
        float or None
            Maximized or conditional value, or None for unsupported or degenerate fits.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def model(self) -> str:
        """Estimator family used to assemble the report.

        Returns
        -------
        str
            Identifies the model independently of its equation names.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def n_obs(self) -> int:
        """Number of observations used in estimation.

        Returns
        -------
        int
            Excludes discarded autoregressive lags. State-space reports count calendar dates
            including gaps and give observed cell counts in warnings.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def null_log_likelihood(self) -> float | None:
        """Log likelihood of the corresponding null model.

        Returns
        -------
        float or None
            Uses a constant or a zero mean without an intercept on the same sample.
            Returns None for models without a reported null likelihood.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def prediction_band(self) -> ReportBand:
        """Interpretation of the out-of-sample bands.

        Returns
        -------
        ReportBand
            Confidence limits cover a fitted mean. Prediction limits also include future
            innovations. Unavailable indicates point estimates alone.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def prediction_csv(self) -> str:
        """Full-precision forecast or prediction table.

        Returns
        -------
        str
            CSV ordered by step then equation, with a header, original text labels and empty fields
            for missing numeric values. Only the header remains when predictions are absent.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def predictions(self) -> list[ReportedPrediction]:
        """New observations or forecasts in response units.

        Returns
        -------
        list[ReportedPrediction]
            One row per one-based step and equation, empty without predictions. Check
            prediction_band for the meaning of the limits. Missing values remain None.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def r_squared(self) -> float | None:
        """Proportion of sample variation explained by the model.

        Returns
        -------
        float or None
            Includes absorbed effects and respects analytic weights. Returns None for
            unsupported models or undefined response variation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rank(self) -> int | None:
        """Numerical rank of the design per equation.

        Returns
        -------
        int or None
            Number of independent design directions when identified.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def reference_df(self) -> int | None:
        """Degrees of freedom for the coefficient reference distribution.

        Returns
        -------
        int or None
            Present for Student t inference and absent for a normal reference.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def replication(self) -> str | None:
        """Optional record of the estimation and reporting choices.

        Returns
        -------
        str or None
            Engine version and model-specific details, or None unless requested.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def residual_df(self) -> int | None:
        """Residual degrees of freedom per equation.

        Returns
        -------
        int or None
            Remaining sample degrees of freedom when applicable.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def residuals(self) -> list[float] | None:
        """Model residuals or innovations in estimation order.

        Returns
        -------
        list[float] or None
            Flattened by row then equation, or None when unavailable. The model can
            report innovations on a different scale from the level forecasts.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def response(self) -> list[float] | None:
        """Retained outcomes in their original units.

        Returns
        -------
        list[float] or None
            Flattened by row then equation, or None when the estimator omits outcomes.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rows(self) -> list[int]:
        """Original row positions of the retained sample.

        Returns
        -------
        list[int]
            Zero-based input indices, empty when unmapped. State-space reports include every calendar
            date. Regime reports exclude lag history and holdout.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def simultaneous(self) -> bool:
        """Whether coverage applies jointly within each table.

        Returns
        -------
        bool
            True for Bonferroni-adjusted intervals.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def spectral_radius(self) -> float | None:
        """Largest absolute companion root.

        Returns
        -------
        float or None
            Dimensionless stability diagnostic for supported autoregressions.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def terms(self) -> list[str]:
        """Names of the reported coefficients.

        Returns
        -------
        list[str]
            Display order shared by the equations and any retained design.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def text(self) -> str:
        """Plain-text report for printing.

        Returns
        -------
        str
            Uses the requested display precision without rounding the numerical tables.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def warnings(self) -> list[str]:
        """Estimation caveats and unavailable diagnostics.

        Returns
        -------
        list[str]
            Model-specific explanations in the order emitted by the report.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def weights(self) -> list[float] | None:
        """Analytic weights on retained observations.

        Returns
        -------
        list[float] or None
            Explicit weights in estimation order, absent for unweighted fits.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> ReportFitPlots:
        """Plot coefficient intervals, predictions and sample diagnostics.

        Returns
        -------
        ReportFitPlots
            Call to draw coefficients or choose a named chart. Pass ax to use an existing Matplotlib axes.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_prediction_table(self) -> ArrowTable:
        """Export full-precision predictions or forecasts by step and equation.

        Returns
        -------
        ArrowTable
            One row per one-based step and equation, with estimate, standard error and
            interval endpoints in outcome units, coverage fraction, band and simultaneous
            flag. Missing quantities remain null. The table is empty without predictions.

        Raises
        ------
        ValueError
            The stored report dimensions, steps, intervals or equation order are invalid.
        RuntimeError
            The Arrow columns cannot be constructed.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export coefficient estimates and inference by equation and term.

        Returns
        -------
        ArrowTable
            One row per equation and term in display order, retaining full precision.
            Each estimate carries nullable standard error, test statistic, p-value and interval
            endpoints, plus level, band and simultaneous coverage flag.

        Raises
        ------
        ValueError
            The report dimensions, term order or intervals are inconsistent.
        RuntimeError
            The Arrow columns cannot be constructed.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export coefficient estimates and inference by equation and term.

        Returns
        -------
        pd.DataFrame
            One row per equation and term, retaining full precision, coverage fraction,
            band and simultaneous flag. Unavailable statistics remain missing.

        Raises
        ------
        ValueError
            The report dimensions, term order or intervals are inconsistent.
        RuntimeError
            The Arrow columns cannot be constructed.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export coefficient estimates and inference by equation and term.

        Returns
        -------
        pl.DataFrame
            One row per equation and term, retaining full precision, coverage fraction,
            band and simultaneous flag. Unavailable statistics remain missing.

        Raises
        ------
        ValueError
            The report dimensions, term order or intervals are inconsistent.
        RuntimeError
            The Arrow columns cannot be constructed.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export coefficient estimates and inference by equation and term.

        Returns
        -------
        pyarrow.Table
            One row per equation and term, retaining full precision, coverage fraction,
            band and simultaneous flag. Unavailable statistics remain missing.

        Raises
        ------
        ValueError
            The report dimensions, term order or intervals are inconsistent.
        RuntimeError
            The Arrow columns cannot be constructed.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

def bounded_regression(spec: BoundedRegressionSpec) -> BoundedRegressionFit:
    """Estimate regression exposures with coefficient bounds by minimizing half the sum of squared residuals.

    Parameters
    ----------
    spec : BoundedRegressionSpec
        Supply x as finite observation rows with independent columns and at least one row per
        coefficient. Include any intercept as a column of ones. Give one finite y per row. In
        column order supply unique nonblank names, initial coefficients in response units per
        predictor unit and optional bounds with lower and upper in the same units. Omit either
        side for no limit. Start strictly inside each interval. Final estimates may reach either
        endpoint.

        Choose method lbfgs (default, up to eight history pairs), bfgs, active_set (least squares
        on free coefficients), simplex or scalar (one regressor and two finite bounds). Positive
        max_iterations defaults to 500.

    Returns
    -------
    BoundedRegressionFit
        Coefficients, fitted values, residuals, objective, analytic and projected gradients,
        iteration count, initial transformed coordinates, inverse transforms, derivatives and
        log Jacobian on the interior. Nonnegative lower_multipliers and upper_multipliers
        follow coefficient order. Stationarity subtracts the lower multipliers from the
        objective gradient and adds the upper multipliers.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The design lacks rank or a bound, starting point or solver control is invalid.
    RuntimeError
        A solver fails to converge or cannot resolve the projected gradient.

    Sources
    -------
    - Nocedal and Wright (2006). Numerical Optimization.
      https://doi.org/10.1007/978-0-387-40065-5
    - Nelder and Mead (1965). A Simplex Method for Function Minimization.
      https://doi.org/10.1093/comjnl/7.4.308

    docs/REFERENCES.md#shared-econometric-workflows

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("bounded_regression_spec.schema.json"))["examples"][0]
    >>> "projected_gradient" in econ.bounded_regression(spec)
    True
    """
    ...

def citations(spec: CitationSpec) -> CitationFit:
    """Resolve ordered methodological references from a fitted result, method or publication keys.

    Parameters
    ----------
    spec : CitationSpec
        Supply method or fit, or just explicit keys or data credits. Use linear, kpss, adf,
        unit_root, engle_granger, johansen, identify or steady_state as the method string or as
        the single key mapping to a fitted result in fit. A fit contributes option metadata
        without rerunning estimation. Append case-sensitive publication keys and plain-text data
        credits in order. Supply at most 512 keys and credits combined, each a nonblank line of
        at most 2048 UTF-8 bytes without control characters. Choose format aea (default), bibtex,
        html or latex.

    Returns
    -------
    CitationFit
        Recognized keys in first-use order, bibliographic entries, rendered text, distinct
        unknown keys, recorded choices, data credits and applicable critical-value provenance.
        Unknown keys are omitted from the rendered text and listed in unknown.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The request is empty, method and fit both appear, or a key, credit or model
        metadata violates the input limits.

    Sources
    -------
    - Example method from Golub and Reinsch (1970). Singular Value Decomposition and Least
      Squares Solutions.
      https://doi.org/10.1007/BF02163027

    docs/REFERENCES.md#shared-econometric-workflows

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("citation_spec.schema.json"))["examples"][0]
    >>> econ.citations(spec)["unknown"]
    ['missing']
    """
    ...

def dataset(spec: DatasetSpec) -> DatasetFit:
    """Browse the offline economic dataset catalogue or validate a pinned CSV extract.

    Parameters
    ----------
    spec : DatasetSpec
        Pass an empty dictionary for the catalogue or a case-sensitive key to inspect one entry. To
        load data supply key, exact vintage and file with bytes, sha256 (lowercase hexadecimal
        digest of those exact bytes), source, licence, permitted_uses and synthetic flag. Use
        unquoted UTF-8 CSV up to 16 MiB with key and vintage before the axes and measurements on
        each row. Blank numeric cells preserve permitted gaps. Supply bytes as a list of integers
        from 0 through 255.

        For FRED and PWT supply variables in header order with distinct case-sensitive labels,
        units and transformation strings. FRED requires eligible series, code "1" through "7" and
        agency BEA, BLS, Census, DOL, FRB, Treasury or FHFA. Omit agency for PWT. Omit variables
        for fixed layouts. Transformation codes are recorded without transforming the
        observations.

    Returns
    -------
    DatasetFit
        Matching catalogue entries and optional data with row axes, row-major values,
        provenance and a verified checksum. Only Nile and Stackloss have a catalogue
        sha256. A true reference_match requires nonsynthetic bytes matching that
        independent pin. Catalogue inclusion conveys no redistribution rights.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The key, vintage, file size, digest, provenance, layout, data or codebook is invalid.

    Sources
    -------
    - McCracken and Ng (2016). FRED-MD: A Monthly Database for Macroeconomic Research.
      https://doi.org/10.1080/07350015.2015.1086655
    - McCracken and Ng (2020). FRED-QD: A Quarterly Database for Macroeconomic Research.
      https://doi.org/10.3386/w26872

    docs/REFERENCES.md#shared-econometric-workflows

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("dataset_spec.schema.json"))["examples"][0]
    >>> econ.dataset(spec)["data"]["synthetic"]
    True
    """
    ...

def exhibit(spec: ExhibitSpec) -> ExhibitFit:
    """Select and group labelled model coordinates, preserving gaps, intervals and publication provenance.

    Parameters
    ----------
    spec : ExhibitSpec
        Supply title, source, x_label, x_unit and data. Use series rows with variable, unit,
        optional shock and group, strictly increasing x, y with None for gaps and an optional
        band containing kind, level and paired lower and upper endpoints with None for gaps.
        Optional x_labels give one distinct category per coordinate. Shared categorical
        axes must use the same coordinates and labels.
        Choose confidence, prediction, credible or simultaneous with a level in (0, 1), or
        sensitivity without a level. For model-derived coordinates supply one data key
        with its complete fit and any required units, labels and view. Regression
        keys include linear, iv, fixed_effects, logit, count, choice, censored,
        robust, quantile and rolling. Select ardl, ardl_prediction, ardl_simulation,
        ardl_bounds, arima, sarima, var, bvar, bayesian_var, tvp_var or conditional_var
        for time series. Other keys include correlogram, spectrum, transfer, filter_response, hp, seasonal,
        revision, decomposition, risk_replay, garch, volatility_forecast, kalman,
        linear_state, particle, regime, switching, pca, static_factor, dynamic_factor,
        draw_diagnostics, shocks, dynamics, did, projection, network, transition,
        policy and policy_shifts. Select variables, shocks or groups in display order. Set
        panels to variable (default), shock, group, series or overlay. Set shared_x
        or shared_y to True for common ranges. A shared vertical axis requires like
        units. A requested level must already be present in every selected series.
        Annotations carry text and x within the displayed range. Omit variable to
        annotate every panel. Renderers must escape plain Unicode labels.

    Returns
    -------
    ExhibitFit
        Publication labels, source, ordered panels with label, unit, x_range, y_range, series
        and annotations. Missing values remain None. Call fit.plot() for the whole figure
        or fit.plot.panel(label, ax=ax) for one panel on an existing Matplotlib axes.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        A selector is unknown, shared axes use incompatible units or coordinates or bands
        disagree, or a panel has no finite vertical range.

    Sources
    -------
    docs/REFERENCES.md#shared-econometric-workflows

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("exhibit_spec.schema.json"))["examples"][0]
    >>> econ.exhibit(spec).title
    'Demand <supply> & policy'
    """
    ...

def expectation(spec: ExpectationSpec) -> ExpectationFit:
    """Integrate forecast moments under correlated normal or independent uniform shocks.

    Parameters
    ----------
    spec : ExpectationSpec
        Specify 1 to 19 coordinates. Set law to normal with a finite mean vector and matching
        symmetric positive definite covariance, or unit_uniform with a dimension for independent
        draws on [0, 1]. Supply at least one term with one integer power from 0 through 24 per
        coordinate. Optional tilt gives one finite loading per coordinate. The integrand
        multiplies the monomial by the exponential of the dot product of tilt and the draw.

        Choose order 5, 7, 10, 15 or 20 for normal shocks and 2, 4, 8 or 16 for uniforms. Each
        grid is limited to one million joint nodes. Omit tolerance for a single grid. A finite
        positive tolerance requires a higher available order. Refinement stops when every
        absolute change is within tolerance times the larger of one and the new estimate
        magnitude.

    Returns
    -------
    ExpectationFit
        Moment values in input order, final order, total nodes evaluated and
        absolute changes from the preceding order, or None for a fixed order. The changes
        measure agreement between grids and provide no guaranteed error bound.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Dimensions, covariance, powers, order or node budget are invalid.
    RuntimeError
        Integration overflows or refinement cannot reach the requested tolerance.

    Sources
    -------
    - Golub and Welsch (1969). Calculation of Gauss Quadrature Rules.
      https://doi.org/10.1090/S0025-5718-69-99647-1

    docs/REFERENCES.md#shared-econometric-workflows

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("expectation_spec.schema.json"))["examples"][0]
    >>> econ.expectation(spec)["order"]
    7
    """
    ...

def generate_batch(spec: GeneratorBatchSpec) -> GeneratorBatchFit:
    """Simulate consecutive indexed PCG64 replicates and retain failures in draw order.

    Parameters
    ----------
    spec : GeneratorBatchSpec
        Supply a generate_sample request under sample with a seeded source.
        Its unsigned 64-bit seed string (decimal digits without signs or leading
        zeros) and zero-based unsigned 32-bit replicate identify
        the first stream. Set replications to the positive number of streams
        and chunk_size to the number scheduled together, from one through
        replications. Chunk boundaries do not change the streams.

    Returns
    -------
    GeneratorBatchFit
        Seed, failed count and ordered outcomes. Each includes its replicate
        index and either a simulated sample or a draw-specific computation error.
        Invalid inputs abort the entire batch.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The design or batch controls are invalid, the source uses fixed draws,
        the final replicate exceeds the unsigned 32-bit range or the batch
        exceeds the resource limits.

    Sources
    -------
    - O’Neill (2014). PCG: A Family of Simple Fast Space-Efficient Statistically Good Algorithms
      for Random Number Generation.
      https://pcg-random.org/pdf/hmc-cs-2014-0905.pdf

    docs/REFERENCES.md#econometrics

    Examples
    --------
    >>> from finstack_quant import econ
    >>> sample = {
    ...     "design": {"family": "hac", "parameters": {"rho": 0.5}},
    ...     "observations": 2,
    ...     "source": {"kind": "seeded", "seed": "18446744073709551615", "replicate": 7},
    ... }
    >>> run = econ.generate_batch({"sample": sample, "replications": 3, "chunk_size": 2})
    >>> [draw["replicate"] for draw in run["outcomes"]]
    [7, 8, 9]
    """
    ...

def generate_sample(spec: GeneratorSpec) -> GeneratorFit:
    """Generate an economic study with explicit innovations or a replayable PCG64 stream and retain its latent truth.

    Parameters
    ----------
    spec : GeneratorSpec
        Supply design with family and parameters. Set observations to the positive retained row
        count and burn_in to the number of discarded initial rows (default zero). Families cross,
        propensity, panel and staggered require zero burn-in. Other families are hac, time,
        vector, factors, multivariate_garch, policy_effects and structural.

        Use source kind fixed for a finite standard-normal innovation row per simulated row
        including burn-in, in the design’s driver order. For kind seeded use an unsigned 64-bit
        decimal seed string such as "0" or "42" without signs or leading zeros, and a zero-based
        unsigned 32-bit replicate. The optional boolean mask has one row per retained observation
        and one column per output. A False flag hides a value without changing subsequent draws.
        Selection and quarterly aggregation can still create gaps.

    Returns
    -------
    GeneratorFit
        Ordered names, observed rows with missing entries, full innovation rows, burn-in
        count, optional seed and replicate, and named numerical truth vectors including latent
        paths before masking or burn-in removal.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The design, parameter dimensions, retained count, innovations or mask are invalid.
    RuntimeError
        A generated value or its latent path cannot be represented.

    Sources
    -------
    - O’Neill (2014). PCG: A Family of Simple Fast Space-Efficient Statistically Good Algorithms
      for Random Number Generation.
      https://pcg-random.org/pdf/hmc-cs-2014-0905.pdf

    docs/REFERENCES.md#shared-econometric-workflows

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("generator_spec.schema.json"))["examples"][0]
    >>> econ.generate_sample(spec)["values"]
    [[2.0, 2.0], [1.0, -2.0]]
    """
    ...

def matrix_diagnostics(spec: MatrixDiagnosticsSpec) -> MatrixDiagnosticsFit:
    """Check a matrix spectrum and optionally solve, invert or factor it under explicit numerical policies.

    Parameters
    ----------
    spec : MatrixDiagnosticsSpec
        Supply a finite nonempty rectangular matrix with rows for equations and columns for
        unknowns. Rank counts singular values strictly above relative_cutoff times the largest.
        The optional fraction in (0, 1) defaults to, and cannot effectively fall below, machine
        epsilon times the larger dimension. Supplying rhs with one finite value per row requests
        a solve on the original full-rank square matrix.

        Omit inverse and cholesky to skip them. For inverse choose strict (full-rank square),
        pseudo (also rectangular) or a ridge object with a positive ridge field for a square
        matrix. For symmetric square inputs choose cholesky strict (positive definite), pivoted
        (positive semidefinite) or a jitter object with a positive jitter field. Each shift adds
        to the diagonal in matrix units only for its requested operation.

    Returns
    -------
    MatrixDiagnosticsFit
        Original singular values, rank, effective cutoff and condition (None at rank loss),
        requested solution, inverse and Cholesky rows, zero-based pivot order, residuals,
        explicit ridge and jitter, and reserved workspace bytes. A singular identifying
        equation fails even when a robust inverse or factor was requested.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Dimensions or policies disagree, or the requested solve or strict inverse is singular.
    RuntimeError
        Factorization fails or the residual exceeds 1e-8 relative to the largest target
        magnitude (absolute for a zero target).

    Sources
    -------
    - Golub and Reinsch (1970). Singular value decomposition and least squares solutions.
      https://doi.org/10.1007/BF02163027
    - Penrose (1955). A generalized inverse for matrices.
      https://doi.org/10.1017/S0305004100030401

    docs/REFERENCES.md#shared-econometric-workflows

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("matrix_diagnostics_spec.schema.json"))["examples"][0]
    >>> econ.matrix_diagnostics(spec)["rank"]
    2
    """
    ...

def prepare_sample(spec: PreparationSpec) -> PreparationFit:
    """Freeze labelled releases, audit missing observations and transform contiguous series separately for each entity.

    Parameters
    ----------
    spec : PreparationSpec
        Supply one row per release with unique id, entity, integer period and two dates in days
        since 1970-01-01. Select peers and set inclusive limits origin for the period,
        data_cutoff for period_end and as_of for available. The latest eligible revision replaces
        the entire row, including gaps. Set frequency to positive periods per year. Positive lag
        and lead default to one period.

        Give each column its original unit and one values array tagged float, integer or boolean
        in release order. Use None for gaps or False in the optional present mask. Integer
        magnitudes must not exceed 2^53−1. Use select for column order or omit for lexical order.
        Optional column metadata includes rename, description and nonnegative hp_lambda for
        separate two-sided HP components.

        Set missing to keep (default), interpolate, group_mean or a factors object with positive
        rank below the selected column count. Repair runs within each entity before
        transformation. Column code 1 keeps levels (default), 2–3 difference levels once or
        twice, 4 takes logs, 5–6 difference logs once or twice and 7 differences decimal growth
        rates. Codes 4–7 require positive levels. Gaps restart the transformation. Set
        common_sample to True to remove incomplete rows from the dense view only.

    Returns
    -------
    PreparationFit
        Calendar of levels and exact shifts, transformed matrix with aligned None entries, row
        labels, column summaries, cell repairs, inverse paths, group and balance diagnostics,
        optional dense rows and historical components. Each usable cell dates the latest
        release required for that transformed value. The retained indices refer to the
        calendar, while source_rows maps calendar rows to original inputs.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Identifiers, peers, dates, units, column lengths or transformation settings are
        inconsistent.
    RuntimeError
        A repair, historical decomposition or transformation fails numerically.

    Sources
    -------
    - McCracken and Ng (2016). FRED-MD: A Monthly Database for Macroeconomic Research.
      https://doi.org/10.1080/07350015.2015.1086655
    - Hodrick and Prescott (1997). Postwar U.S. Business Cycles: An Empirical Investigation.
      https://business.columbia.edu/faculty/research/postwar-us-business-cycles-empirical-investigation

    docs/REFERENCES.md#shared-econometric-workflows

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("preparation_spec.schema.json"))["examples"][0]
    >>> econ.prepare_sample(spec)["calendar"]["sample"]["source_rows"]
    [1, 2, 0]
    """
    ...

def prepared_table(fit: PreparationFit) -> ArrowTable:
    """Export aligned observations with their release metadata and transformed values.

    Parameters
    ----------
    fit : PreparationFit
        A complete prepare_sample result in its original selected row order. Keep the calendar,
        labels, variables and transformed matrix together. This view includes rows with missing cells
        even when common_sample selects a smaller dense block. For a decision date, prepare the as-of
        vintage and check each transformed cell against fit['usable'][row][column]. Review
        uses_future for retrospective operations and retained for estimation membership.

    Returns
    -------
    ArrowTable
        The Arrow columns id, entity, period, period_end, available, revision, source_row and label,
        then each transformed series in selected order. Source rows are zero-based. The available day
        dates the source observation alone. Interpolation and other transformations may require later
        publications. Missing labels and observations remain null. Use to_pyarrow() to obtain a
        PyArrow table when PyArrow is installed.

    Raises
    ------
    TypeError
        The fit is not a dictionary or contains unserializable values.
    ValueError
        The result is malformed or its row counts, variables or labels disagree.
    RuntimeError
        The Arrow columns cannot be constructed.

    Sources
    -------
    docs/REFERENCES.md#shared-econometric-workflows

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> fit = json.loads(econ.schema.get("preparation_fit.schema.json"))["examples"][0]
    >>> econ.prepared_table(fit).num_rows
    3
    """
    ...

def report(spec: ReportSpec) -> ReportFit:
    """Inspect regression and time-series estimates and export coefficient and prediction reports.

    Parameters
    ----------
    spec : ReportSpec
        Supply model with a kind and a response label for scalar outcomes. For linear and logit
        supply fit, the original flat row-major x excluding the implicit constant, y and any
        original positive linear weights. Robust and quantile also take fit. These four models
        accept new flat rows in predict in the original slope order. Count, censored and choice
        rerun the original spec. Set robust for HC0 count covariance. For iv supply spec, y, flat
        controls, treatment and flat instruments. For fixed_effects use spec, flat x and y. Use
        the original panel order before pruning. Pass typed fits directly in the model
        dictionary.

        ARDL takes spec, flat x, nullable y, integer quarter periods and optional predict with
        history, drivers and end. SARIMA uses spec including its level. Kalman and linear_state
        take spec, measurement names and states with fixed observation loadings. Kalman needs
        nullable date-major y. Omit observation_path for linear_state. Regime and pca take fit
        for point estimates. Use arima with fit for level forecasts or garch with fit and
        forecast for variance in squared return units. VAR takes fit and original flat x, with
        optional replacement history of exactly the last lag block in chronological order. BVAR
        needs fit and at least two retained draws to change marginal predictive coverage from
        80%.

        Fields in scope override options individually. Set level in (0, 1). Linear, iv,
        fixed_effects and sarima default to their supplied level. Stored bootstrap percentiles
        require the original pointwise level. Other micro models default to 90%, BVAR to 80% and
        remaining models to 68%. Optional terms permute all labels. Presentation digits range
        from 0 to 15 (default four). Set simultaneous for separate Bonferroni adjustments within
        each table where supported. It defaults off, as do replication details and the diagnostic
        log.

    Returns
    -------
    ReportFit
        Full precision coefficients and predictions, retained sample and design when
        available, fit criteria, uncertainty conventions and diagnostics. CSV retains
        numerical precision. Text, HTML and LaTeX use presentation digits. State models
        count calendar dates including gaps. Check warnings for observed cell counts.
        Linear state fitted signals use full-sample smoothing and can depend on later data.
        Call result.plot() for coefficients or result.plot.predictions() for forecasts.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The supplied sample disagrees with the fit or a level, term order or prediction shape
        is invalid.
    RuntimeError
        Coefficient inference or prediction fails numerically.

    Sources
    -------
    - Dunn (1961). Multiple Comparisons among Means.
      https://doi.org/10.1080/01621459.1961.10482090

    docs/REFERENCES.md#shared-econometric-workflows

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("report_spec.schema.json"))["examples"][0]
    >>> econ.report(spec).terms
    ['x', 'intercept']
    """
    ...

def restore_sample(spec: RestorationSpec) -> RestorationFit:
    """Invert dated stationarity transformations using per-series level anchors.

    Parameters
    ----------
    spec : RestorationSpec
        Supply one nonempty path per variable, entity and uninterrupted spell. Keep the original
        unit and code (1 through 7) fixed for each variable across entities. Set first to the
        first transformed period. Give consecutive finite transformed values and the original
        level anchors immediately preceding first, oldest first. Codes 1 and 4 need zero anchors,
        2 and 5 one, and 3, 6 and 7 two. Code 7 uses changes in decimal growth rates. Append
        forecasts in transformed units. Output periods for one variable and entity must be
        disjoint.

    Returns
    -------
    RestorationFit
        Restored paths in request order with original names, entities, units, consecutive
        periods and recursively recovered levels. Anchor observations are excluded.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        A path is empty, overlaps another, has invalid units, code or anchors, or
        produces an unrepresentable period or level. Codes 4–7 require positive levels.

    Sources
    -------
    docs/REFERENCES.md#shared-econometric-workflows

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("restoration_spec.schema.json"))["examples"][0]
    >>> econ.restore_sample(spec)["paths"][0]["periods"]
    [3]
    """
    ...

def study_archive(spec: StudyArchiveSpec) -> StudyArchiveFit:
    """Pack or selectively reload validated econometric studies and verify their replication metadata.

    Parameters
    ----------
    spec : StudyArchiveSpec
        Select one operation by key. For pack supply a name and 1–256 entries in directory order,
        each with a unique key and an input tagged regression, logit, robust, quantile, pca,
        arima, ardl, kalman, garch, data, series, posterior, structural, generator or report.
        Store training observations in estimation order and predictions in original units. Set
        compress for zlib per record (default off). Optional sources contribute names and hashes
        only.

        Other operations require complete bytes as integers from 0 through 255 and the exact
        engine version used for packing. Limit archives and total expanded records to 16 MiB
        each. For read omit keys for all records, pass distinct keys in return order or an empty
        list for inspection only. For compare supply other archive bytes and set timestamps to
        include time labels (default off). For verify provide available entries and sources.
        Omitted inputs are reported as missing. Files remain host-owned.

    Returns
    -------
    StudyArchiveFit
        Reference manifest, all directory keys, JSON and TOML manifests and replication
        examples. Only pack fills bytes and only read fills records. Compare and verify
        can succeed with discrepancies. Check both missing and differences.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        An archive, entry key, source fingerprint or requested operation is invalid.
    RuntimeError
        A requested study fails numerically.

    Sources
    -------
    docs/REFERENCES.md#shared-econometric-workflows

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> spec = json.loads(econ.schema.get("study_archive_spec.schema.json"))["examples"][0]
    >>> econ.study_archive(spec)["keys"]
    ['ols']
    """
    ...
