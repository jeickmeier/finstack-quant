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
            Includes fitted likelihood parameters when defined.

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
            Uses the retained sample size when available.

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
            Identifies the statistical construction or marks intervals unavailable.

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
            Multiplier for standard errors when the report uses a reference distribution.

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
            CSV with quoted labels and blank fields for unavailable quantities.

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
            Stored design cutoff when the estimator provides it.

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
            Columns follow terms and use observed treatment for IV. Absorbed effects are excluded.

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
            Flat values in outcome units, including absorbed effects where applicable.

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
            Empty when logging is disabled.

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
            Maximized or conditional value when defined by the estimator.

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
            Excludes discarded initial lags for autoregressions.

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
            Uses a constant or a zero mean on the same sample, when supported.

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
            Describes uncertainty around predictions or marks it unavailable.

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
            CSV ordered by prediction step and then by equation, with a header.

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
            Step-major rows with one entry per equation, empty without predictions.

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
            Includes absorbed effects and respects any analytic weights when defined.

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
            Plain text when replication details were requested.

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
        """Observed responses minus fitted values.

        Returns
        -------
        list[float] or None
            Flat residuals in outcome units, aligned with the retained sample.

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
            Flat observations in estimation order where supplied by the estimator.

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
            Zero-based indices, empty if the model does not supply a mapping.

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
            One row per step and equation with estimate, standard error, interval
            endpoints in outcome units, level, band and simultaneous flag. Missing
            quantities remain null. The table is empty for reports without predictions.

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
            A table of coefficient estimates and inference by equation and term in display order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export coefficient estimates and inference by equation and term.

        Returns
        -------
        pd.DataFrame
            A table of coefficient estimates and inference by equation and term in display order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export coefficient estimates and inference by equation and term.

        Returns
        -------
        pl.DataFrame
            A table of coefficient estimates and inference by equation and term in display order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export coefficient estimates and inference by equation and term.

        Returns
        -------
        pyarrow.Table
            A table of coefficient estimates and inference by equation and term in display order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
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
        Supply finite observation rows x, response y, unique coefficient names and strictly
        interior initial coefficients. Include any constant column explicitly. Optional bounds
        give lower and upper limits per coefficient, with omitted sides unbounded. Bounds are
        closed for the fit. Choose method lbfgs (default), bfgs, active_set for a sequence
        of least-squares solves on free coefficients, simplex or scalar (one regressor and
        two finite bounds). Positive max_iterations defaults to 500.
        Limited-memory history defaults to eight pairs.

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
        Select method or fit, or supply publication keys alone. Choose linear, kpss,
        adf, unit_root, engle_granger, johansen, identify or steady_state as a method
        name or as the single key mapping to the corresponding fitted result in fit.
        Add case-sensitive keys in order and optional data credits as plain text.
        Choose format aea (default), bibtex, html or latex.

    Returns
    -------
    CitationFit
        Recognized keys in first-use order, bibliographic entries, rendered text, distinct
        unknown keys, recorded choices, data credits and applicable critical-value provenance.
        Missing keys remain visible in unknown.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        A key is blank, a method and a fit are both present or the request has no citation
        source.
    RuntimeError
        The requested reference list cannot be rendered.

    Sources
    -------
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
        Omit all fields to list thirteen entries. Supply key to filter and vintage for an
        exact edition. To load, supply both plus file containing normalized UTF-8 CSV bytes,
        lowercase SHA-256, source, licence, permitted_uses and a synthetic flag. Provide
        ordered variables with units and transformation metadata for FRED and PWT. Blank
        numeric fields preserve permitted missing observations.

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
        The vintage, file digest, provenance, layout or variable metadata is invalid.
    RuntimeError
        The dataset cannot be decoded into a representable table.

    Sources
    -------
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
        Optional annotations carry x, text and a variable label. All text is plain
        Unicode and requires escaping by renderers.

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
        disagree.
    RuntimeError
        A plot range cannot be represented numerically.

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
        Supply law as normal with a mean vector and symmetric positive definite
        covariance or unit_uniform with a dimension. Each term has one integer
        power from 0 to 24 per coordinate. Optional tilt coefficients multiply
        coordinates in the exponent. Set order to 5, 7, 10, 15 or 20 for Gaussian
        quadrature or 2, 4, 8 or 16 for uniforms. Omit tolerance for a fixed order.
        A positive tolerance requests increasing orders until each change is within
        tolerance times the larger of one and the last magnitude.

    Returns
    -------
    ExpectationFit
        Moment values in input order, final order, total nodes evaluated and
        changes from the preceding order if adaptive.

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
        Its decimal unsigned 64-bit seed and zero-based replicate identify
        the first stream. Set replications to the positive number of streams
        and chunk_size to the number scheduled together, from one through
        replications. Chunk boundaries do not change the streams.

    Returns
    -------
    GeneratorBatchFit
        Seed, failed count and ordered outcomes. Each includes its replicate
        index and either a simulated sample or a draw-specific error.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The design or batch controls are invalid, the source uses fixed draws,
        the final replicate exceeds the unsigned 32-bit range or the batch
        exceeds the resource limits.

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
        Provide a design with family and parameters, a positive observations count and
        optional burn_in (default zero). Choose cross, propensity, hac, panel, staggered,
        time, vector, factors, multivariate_garch, policy_effects or structural. Use
        source kind fixed with one standard-normal innovation row per date including
        burn-in, or seeded with a decimal unsigned 64-bit seed string and zero-based
        replicate. An optional Boolean mask has one row per retained observation and
        one column per output, True to retain.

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
        Supply nonempty finite rectangular matrix rows. Optional relative_cutoff in (0,1) is
        floored at machine epsilon times the larger dimension. An optional rhs must identify a
        unique solution of the original square matrix. Choose inverse as strict, pseudo (also
        rectangular) or a ridge object such as {'ridge': 0.5}. Choose cholesky as strict,
        pivoted for positive semidefinite matrices or a jitter object such as {'jitter': 0.5}.
        Each positive diagonal addition is in matrix units and applies only to its requested
        operation.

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
        The numerical factorization or residual calculation fails.

    Sources
    -------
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
        Supply rows with unique id, entity, integer period, period_end and available days
        since 1970-01-01. Map each column name to its original unit and one values dictionary
        tagged float, integer or boolean. Use None for missing cells or False in the optional
        present mask. Integer magnitudes cannot exceed 2^53−1. Set peers, positive
        observations-per-year frequency, origin period and inclusive data_cutoff and as_of
        days. Positive lag and lead default to one. Select columns in select order or omit for
        lexical order. Each column may specify rename, description, FRED code from 1 through 7
        (default 1, levels) and a nonnegative hp_lambda. Choose missing as keep (default),
        interpolate, group_mean or factors with positive rank. Set common_sample to True to
        remove incomplete rows from the dense view.

    Returns
    -------
    PreparationFit
        Calendar of levels and exact shifts, transformed matrix with aligned None entries, row
        labels, column summaries, cell repairs, inverse paths, group and balance diagnostics,
        optional dense rows and historical components.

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
        A complete prepare_sample result in its original selected row order. Keep the
        calendar, labels, variables and transformed matrix together. This view includes rows
        with missing cells even when common_sample selects a smaller dense block.

    Returns
    -------
    ArrowTable
        The Arrow columns id, entity, period, period_end, available, revision, source_row and
        label, then each transformed series in selected order. Source rows are zero-based.
        Missing labels and observations remain null. Use to_pyarrow() to obtain a PyArrow
        table when PyArrow is installed.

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
        Supply model with a kind and a response label for scalar outcomes.
        Linear and logit require fit, the original flat row-major predictors x
        without an implicit intercept, response y and any original linear weights.
        Linear, logit, robust and quantile accept new flat rows in predict.
        Count, censored and choice take the original spec. Set robust for HC0 count
        covariance. For iv pass spec, controls, treatment, instruments and y.
        For fixed_effects use spec, x and y in the original panel order.

        ARDL takes spec, flat x, nullable y, integer quarter periods and optional
        predict with history, drivers and end. SARIMA uses spec including its level.
        Kalman and linear_state take spec, measurement names and states with fixed
        measurement equations. Kalman also needs nullable y in date-major order.
        Regime and pca take fit and report point estimates. Use arima for level
        forecasts or garch with a forecast specification for variance in squared
        return units. VAR requires the original flat x and accepts replacement
        history of exactly the last lag block in chronological order. BVAR requires
        retained draws to change predictive coverage from 80%. Pass typed fits
        directly in the model dictionary where a fit is required.

        Optional options and call-local scope overrides set level in (0,1), terms as a
        permutation, digits from 0 to 15, simultaneous Bonferroni coverage where supported,
        replication details and log diagnostics. Linear and bootstrap results retain
        their stored levels. Other regressions default to 90%, classical time series
        to 68% and BVAR to 80%. Stored bootstrap percentiles cannot change coverage.

    Returns
    -------
    ReportFit
        Full precision coefficients and predictions, retained sample and design when
        available, fit criteria, uncertainty conventions and diagnostics. CSV retains
        numerical precision. Text, HTML and LaTeX use presentation digits.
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
        Supply paths by name, entity and original unit, code from 1 through 7, first
        transformed period, consecutive finite values and chronological original-level
        anchors. Codes 1 and 4 need zero anchors, 2 and 5 one and the rest two. Append
        transformed forecasts to extend a history.

    Returns
    -------
    RestorationFit
        Restored paths in request order with original names, entities, units, consecutive
        periods and recursively recovered levels.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        A path has an invalid code, missing anchors or inconsistent level units.
    RuntimeError
        A restored level or period cannot be represented.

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
        Select one operation with a single key. The pack operation requires a name and
        nonempty entries of key and input. Each input uses one key from regression,
        logit, robust, quantile, pca, arima, ardl, kalman, garch, data, series, posterior,
        structural, generator or report. Store training observations in estimation order
        and any prediction inputs in their original units. Optional compress uses zlib.
        The read operation takes bytes and optional keys in return order. Omit
        keys for all records or pass an empty list to inspect the directory only.
        The compare operation takes bytes, other archive bytes and optional timestamps. The
        verify operation takes bytes, entries and optional sources to check. Supply archive
        bytes as unsigned integers in 0 through 255. Limit archives and total expanded records
        to 16 MiB each and studies to 256 entries. Files remain host-owned.

    Returns
    -------
    StudyArchiveFit
        Archive bytes on pack, ordered keys, typed selected records, JSON and TOML manifests,
        replication examples and separate missing inputs and differences.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        An archive, entry key, source fingerprint or requested operation is invalid.
    RuntimeError
        Compression, serialization or a requested study fails.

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
