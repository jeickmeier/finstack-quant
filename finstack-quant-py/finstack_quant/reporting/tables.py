"""Style pandas DataFrames for notebooks and HTML reports.

Examples:
--------
>>> import pandas as pd
>>> from finstack_quant.reporting import tables
>>> frame = pd.DataFrame({"Return": [0.012, -0.004]}, index=["Fund", "Index"])
>>> report = frame.pipe(tables.style, formats="{:+.1%}", signed=["Return"])
>>> "+1.2%" in report.to_html()
True
"""

from __future__ import annotations

from collections.abc import Callable, Hashable, Mapping, Sequence
from html import escape
from itertools import batched, count
from math import inf, isfinite, isnan, nan
import sys
from typing import TYPE_CHECKING, Any

from ._theme import _ADVERSE_TEXT, _COBALT, _GRID, _INK, _LABEL, _colormap

if TYPE_CHECKING:
    import pandas as pd
    from pandas.io.formats.style import Styler
    from pandas.io.formats.style_render import CSSStyles, ExtFormatter

    from finstack_quant._wire import econ as _wire
    from finstack_quant.econ import LinearFit, LogitFit, QuantileFit, RobustFit

__all__ = ["forecast_grid", "heatmap", "predictions", "show", "style"]

type _Formats = str | Mapping[Hashable, str] | None
_TABLE_IDS = count()


def _forecast_record(fit: object) -> Mapping[str, Any]:
    """Unwrap the fitted model without copying unrelated diagnostics or simulation draws."""
    from finstack_quant.econ import VarFit

    if isinstance(fit, Mapping):
        fit = fit.get("fit", fit.get("system", fit))
    if isinstance(fit, VarFit):
        return {"spec": fit.spec, "forecasts": fit.forecasts}
    if isinstance(fit, Mapping) and ("forecasts" in fit or "transitory_radius" in fit):
        return fit
    raise TypeError("Expected a multivariate forecast fit.")


def forecast_grid(
    fit: _wire.VarFit
    | _wire.VarAnalysisFit
    | _wire.BvarFit
    | _wire.SvecFit
    | _wire.VecmSystemFit
    | _wire.StructuralProjectionFit,
    *,
    names: Sequence[str] | None = None,
) -> pd.DataFrame:
    """Display multivariate forecasts by future step and series without refitting.

    Parameters
    ----------
    fit : VarFit or structured fit
        Fitted VAR, VAR analysis, Bayesian VAR, structural VECM, VECM system or
        structural projection. Uses the unrestricted VAR path, posterior predictive
        means for BVAR and zero-shock forecasts for direct projections. All values
        retain their original series units.
    names : sequence of str or None
        Original series labels in estimation order. Required for SVEC and VECM
        system results, which omit the complete series labels. For other fits
        omit this argument or supply exactly the stored order.

    Returns:
    -------
    pandas.DataFrame
        One column per series and a one-based integer index named ``horizon``.
        Unsupported BVAR means and projection steps remain missing in nullable
        floating-point columns. The original fit retains the diagnostic reasons.

    Raises:
    ------
    TypeError
        If the result is not a supported fit.
    ValueError
        If series labels or path dimensions disagree, required labels are missing
        or a VECM system withholds the complete forecast.

    Examples:
    --------
    >>> from finstack_quant import econ
    >>> from finstack_quant.reporting import tables
    >>> model = {"names": ["output"], "lags": 1, "intercept": True, "horizon": 2}
    >>> fit = econ.var([[0], [1], [0], [2], [1], [2], [3]], model)
    >>> tables.forecast_grid(fit).index.tolist()
    [1, 2]
    """
    import pandas as pd

    record = _forecast_record(fit)
    forecasts = record.get("forecasts")
    if forecasts is None:
        raise ValueError(record.get("unavailable") or "The fit has no forecast path.")
    model = record.get("model", record.get("spec"))
    stored = model["names"] if model is not None else record.get("names")
    labels = stored if names is None else names
    if labels is None or isinstance(labels, str) or not len(labels):
        raise ValueError("Supply the original series names in estimation order.")
    columns = list(labels)
    if any(not isinstance(n, str) or not n.strip() for n in columns):
        raise ValueError("Series names must be nonempty strings.")
    if len({n.strip() for n in columns}) != len(columns) or (stored is not None and columns != stored):
        raise ValueError("Series names must be distinct and match the original column order.")
    width = len(columns)
    if model is not None:
        if len(forecasts) != model["horizon"] * width:
            raise ValueError("Forecast count must match the declared horizon and series names.")
        rows = list(batched(forecasts, width))
    else:
        if any(row is not None and len(row) != width for row in forecasts):
            raise ValueError("Each forecast row must have one value per series name.")
        rows = [row if row is not None else [None] * width for row in forecasts]
    index = pd.RangeIndex(1, len(rows) + 1, name="horizon")
    return pd.DataFrame(rows, index=index, columns=columns, dtype="Float64")


def _rules(frame: pd.DataFrame) -> CSSStyles:
    """Scope rules to this Styler and leave cell colours to pandas."""
    from pandas.api.types import is_any_real_numeric_dtype

    rules: CSSStyles = [
        {
            "selector": "",
            "props": f"border-collapse: collapse; background: white; color: {_INK}; "
            "font: 14px/1.45 'IBM Plex Sans', Arial, sans-serif; font-variant-numeric: tabular-nums",
        },
        {
            "selector": "caption",
            "props": f"caption-side: top; text-align: left; color: {_INK}; "
            "font-size: 1.18em; font-weight: 600; padding: 0 0 0.65em",
        },
        {"selector": "th, td", "props": "padding: 0.55em 0.95em; text-align: left; vertical-align: middle"},
        {
            "selector": "thead th",
            "props": f"background: {_INK}; color: white; font-weight: 600; white-space: nowrap",
        },
        {"selector": "thead", "props": f"border-bottom: 3px solid {_COBALT}"},
        {"selector": "tbody tr", "props": f"border-bottom: 1px solid {_GRID}; background: white"},
        {"selector": "tbody tr:nth-child(even)", "props": "background: #F4F8FD"},
        {"selector": "tbody tr:hover", "props": "background: #E4F0FF"},
        {"selector": "tbody th", "props": f"font-weight: 600; color: {_LABEL}"},
    ]
    # Positional classes work for punctuation, non-string labels and MultiIndex columns.
    numeric = [i for i, dtype in enumerate(frame.dtypes) if is_any_real_numeric_dtype(dtype)]
    if numeric:
        rules.append({"selector": ", ".join(f".col{i}" for i in numeric), "props": "text-align: right"})
        rules.append({
            "selector": ", ".join(f"td.col{i}" for i in numeric),
            "props": "font-family: 'IBM Plex Mono', Menlo, Consolas, monospace; font-size: 0.94em",
        })
    return rules


def _check_numeric(frame: pd.DataFrame, columns: Sequence[Hashable]) -> None:
    from pandas.api.types import is_any_real_numeric_dtype

    if not frame.index.is_unique or not frame.columns.is_unique:
        raise ValueError("Cell styles require unique row and column labels.")
    dtypes = frame.dtypes.to_dict()
    for column in columns:
        if not is_any_real_numeric_dtype(dtypes[column]):
            raise TypeError(f"Column {column!r} must contain real numbers.")


def _sign(value: float) -> str:
    from pandas import isna

    if isna(value) or value == 0:
        return ""
    return f"color: {_COBALT if value > 0 else _ADVERSE_TEXT}; font-weight: 600"


def _table(frame: pd.DataFrame) -> Styler:
    """Build the shared HTML table without choosing how to format the data."""
    try:
        from pandas.io.formats.style import Styler
    except ImportError as error:
        raise ImportError("Install finstack-quant-py[tables] to style DataFrames.") from error

    # format_index escapes labels but pandas renders axis names separately.
    names = [escape(n) if isinstance(n, str) else n for n in frame.index.names]
    headers = [escape(n) if isinstance(n, str) else n for n in frame.columns.names]
    if names != frame.index.names or headers != frame.columns.names:
        frame = frame.rename_axis(index=names, columns=headers)
    view = Styler(frame)
    view.set_table_styles(_rules(frame))
    view.format_index(axis=0, escape="html")
    view.format_index(axis=1, escape="html")
    return view


def style(
    frame: pd.DataFrame,
    *,
    caption: str | None = None,
    formats: _Formats = None,
    signed: Sequence[Hashable] = (),
    bars: Sequence[Hashable] = (),
) -> Styler:
    """Apply the cobalt house style to a DataFrame without changing its values.

    Parameters
    ----------
    frame : pandas.DataFrame
        Rows and columns to display in their existing order. The view escapes
        plain string values and labels for HTML. Convert nested objects to
        strings first. Missing cells display an em dash.
    caption : str or None
        Optional plain-text heading above the table.
    formats : str, mapping or None
        Trusted Python format string for every cell or a mapping from exact
        column labels to format strings. Use "{:.1%}" for decimal weights.
        Other cells keep pandas precision with comma grouping.
    signed : sequence of column labels
        Real numeric columns to highlight by sign. Positive values use cobalt,
        negatives use dark gold and zeros retain the default colour. Empty by default.
    bars : sequence of column labels
        Real numeric columns to give zero-based bars, scaled independently
        to each column's range. Empty by default.

    Returns:
    -------
    pandas.io.formats.style.Styler
        Chainable notebook and HTML view with styles scoped to this table.

    Raises:
    ------
    ImportError
        If the optional tables dependencies are unavailable.
    KeyError
        If a requested column is missing.
    TypeError
        If a signed or bar column has a nonnumeric, boolean or complex dtype.
    ValueError
        If cell styles require unique labels or a bar column contains infinity.
        Incompatible format strings can also fail when pandas renders the table.

    Examples:
    --------
    >>> import pandas as pd
    >>> from finstack_quant.reporting import tables
    >>> frame = pd.DataFrame({"Weight": [0.6, 0.4], "P&L": [120, -30]})
    >>> view = tables.style(frame, formats={"Weight": "{:.0%}"}, bars=["Weight"], signed=["P&L"])
    >>> "60%" in view.hide(axis="index").to_html()
    True
    """
    formatter: ExtFormatter | None
    if formats is None or isinstance(formats, str):
        formatter = formats
    else:
        formatter = {}
        labels = set(frame.columns)
        for column, pattern in formats.items():
            if column not in labels:
                raise KeyError(column)
            formatter[column] = pattern
    signed = [signed] if isinstance(signed, str) else list(signed)
    bars = [bars] if isinstance(bars, str) else list(bars)
    if signed or bars:
        _check_numeric(frame, [*signed, *bars])

    view = _table(frame)
    if caption is not None:
        view.set_caption(escape(caption))
    view.format(formatter, escape="html", na_rep="—", thousands=",")
    if signed:
        view.map(_sign, subset=signed)
    for column in bars:
        data = frame[column].dropna()
        if data.isin([inf, -inf]).any():
            raise ValueError(f"Bar column {column!r} contains infinity.")
        if data.ne(0).any():
            negative = "#F7E7C6" if column in signed else _GRID
            # Floating bounds keep the range from overflowing narrow integer dtypes.
            view.bar(
                subset=[column],
                align="mid",
                vmin=min(0.0, float(data.min())),
                vmax=max(0.0, float(data.max())),
                color=[negative, "#CEE5FF"],
                height=70,
                props="min-width: 8em;",
            )
    return view


def _divisors(frame: pd.DataFrame, scale: float | Mapping[str | int, float] | None) -> dict[Hashable, float]:
    """Map each scaled column label to its positive display divisor."""
    if scale is None:
        return {}
    if isinstance(scale, Mapping):
        divisors: dict[Hashable, float] = {}
        for label, divisor in scale.items():
            if label not in frame.columns:
                raise KeyError(label)
            divisors[label] = divisor
    else:
        divisors = dict.fromkeys(frame.columns, scale)
    if not all(isinstance(d, int | float) and isfinite(d) and d > 0 for d in divisors.values()):
        raise ValueError("Display scale divisors must be positive and finite.")
    return divisors


def show(
    frame: pd.DataFrame,
    *,
    index: bool = True,
    header: bool = True,
    float_format: Callable[[float], str] | None = None,
    formatters: Mapping[str | int, Callable[[Any], str]] | None = None,
    na_rep: str = "—",
    scale: float | Mapping[str | int, float] | None = None,
) -> None:
    """Display a house-styled DataFrame in a notebook or write plain text in a script.

    Parameters
    ----------
    frame : pandas.DataFrame
        Rows and columns to show in order. The underlying frame stays unchanged.
    index : bool
        Show row labels by default. Pass False to omit them.
    header : bool
        Show column labels by default. Pass False for a transposed single record.
    float_format : callable or None
        Optional function mapping a floating-point value to display text.
        By default the HTML view shows up to six decimal places and uses
        scientific notation for nonzero magnitudes below 0.0001.
    formatters : mapping or None
        Optional trusted formatting functions keyed by string or integer column label. These take
        precedence over float_format. Labels absent from a slice are ignored.
    na_rep : str
        Text to display for missing values, including ``pd.NA`` in nullable
        (``Float64``, ``Int64``, ``string``, ``boolean``) columns, in both
        the HTML and the plain-text view. Defaults to an em dash.
    scale : float, mapping or None
        Positive display divisor for amounts, such as ``1e6`` to read every
        numeric cell in millions, or a mapping from column labels to divisors
        to scale only those columns. Cells are divided before
        ``formatters`` or ``float_format`` apply; the frame stays unchanged.
        Text and boolean cells are not scaled. State the unit, such as
        "USD m", in the caption or column label. Omit to show values as given.

    Raises:
    ------
    ImportError
        If the tables dependencies are missing in an interactive session.
    KeyError
        If a ``scale`` mapping names a column absent from the frame.
    ValueError
        If a formatting function rejects a cell value or a divisor is not
        positive and finite.

    Examples:
    --------
    >>> import pandas as pd
    >>> from finstack_quant.reporting import tables
    >>> weights = pd.DataFrame({"Weight": [0.25]})
    >>> tables.show(weights, index=False, float_format="{:.0%}".format)  # doctest: +NORMALIZE_WHITESPACE
    Weight
       25%
    >>> amounts = pd.DataFrame({"Revenue": [2_500_000.0], "Margin": [0.31]})
    >>> tables.show(amounts, index=False, scale={"Revenue": 1e6}, float_format="{:,.2f}".format)
    Revenue  Margin
       2.50    0.31
    """
    from pandas.api.extensions import ExtensionDtype
    from pandas.api.types import is_float, is_integer

    divisors = _divisors(frame, scale)

    # Transposed reports can mix labels, integers and floats in one column.
    def format_value(value: Any) -> str:
        if is_float(value):
            if float_format is not None:
                return float_format(value)
            if 0 < abs(value) < 1e-4:
                return f"{value:.6e}"
            return f"{value:,.6f}".rstrip("0").rstrip(".")
        if is_integer(value):
            return f"{value:,}"
        return value if isinstance(value, str) else escape(str(value))

    def scaled(base: Callable[[Any], str], divisor: float) -> Callable[[Any], str]:
        def show_scaled(value: Any) -> str:
            if is_float(value) and isnan(value):
                return na_rep
            return base(value / divisor) if is_float(value) or is_integer(value) else base(value)

        return show_scaled

    given = dict(formatters or {})
    # Keys are column labels, which pandas types as Hashable but its
    # `to_string` stub narrows to `str | int`.
    text_formats: dict[Any, Callable[[Any], str]] = given | {
        label: scaled(given.get(label, format_value), d) for label, d in divisors.items()
    }
    # pandas writes pd.NA in nullable columns as "<NA>" whatever na_rep says: show those cells as missing.
    missing = frame.isna()
    nullable = [
        label
        for label, dtype in frame.dtypes.items()
        if isinstance(dtype, ExtensionDtype) and missing[label].to_numpy().any()
    ]
    plain = frame.copy() if nullable else frame
    for label in nullable:
        plain[label] = frame[label].astype(object).mask(missing[label], nan)
    text = plain.to_string(
        index=index, header=header, float_format=float_format, formatters=text_formats or None, na_rep=na_rep
    )
    ipython = sys.modules.get("IPython")
    if ipython is None or ipython.get_ipython() is None:
        sys.stdout.write(text + "\n")
        return

    from IPython.display import display

    view = _table(frame)
    if not index:
        view.hide(axis="index")
    if not header:
        view.hide(axis="columns")
    formats = {}
    for label in frame.columns:
        base = given.get(label, format_value)
        formats[label] = scaled(base, divisors[label]) if label in divisors else base
    view.format(formats, escape="html", na_rep=escape(na_rep))
    # Stable across notebook replays and distinct even inside a loop.
    html = view.to_html(table_uuid=f"finstack_{next(_TABLE_IDS)}")
    display({"text/plain": text, "text/html": html}, raw=True)


def heatmap(
    frame: pd.DataFrame,
    *,
    caption: str | None = None,
    formats: _Formats = None,
    limit: float | None = None,
) -> Styler:
    """Shade a numeric matrix with the same colour scales as Finstack charts.

    Parameters
    ----------
    frame : pandas.DataFrame
        Real numeric columns sharing a common unit. Missing values display
        an em dash and do not contribute to the colour range.
    caption : str or None
        Optional plain-text heading above the matrix.
    formats : str, mapping or None
        Trusted Python format string for all values or a mapping keyed by
        exact column labels. Defaults to pandas precision with comma grouping.
    limit : float or None
        Omit for a blue scale spanning the whole matrix. A positive finite
        limit sets a symmetric gold-to-blue range from -limit to +limit in
        the data's units. Colours saturate outside this range, preserving values.

    Returns:
    -------
    pandas.io.formats.style.Styler
        Chainable HTML view with a single scale across rows and columns.

    Raises:
    ------
    ImportError
        If the optional tables dependencies are unavailable.
    KeyError
        If a format references a missing column.
    TypeError
        If a column has a nonnumeric, boolean or complex dtype.
    ValueError
        If labels repeat, a value is infinite or the limit is nonpositive or
        nonfinite. Invalid format strings can fail when pandas renders the view.

    Examples:
    --------
    >>> import pandas as pd
    >>> from finstack_quant.reporting import tables
    >>> corr = pd.DataFrame([[1.0, -0.3], [-0.3, 1.0]], index=["A", "B"], columns=["A", "B"])
    >>> view = tables.heatmap(corr, caption="Correlations", formats="{:.2f}", limit=1.0)
    >>> "-0.30" in view.to_html()
    True
    """
    if limit is not None and (not isfinite(limit) or limit <= 0):
        raise ValueError("The heatmap limit must be positive and finite.")
    _check_numeric(frame, list(frame.columns))
    if frame.isin([inf, -inf]).any(axis=None):
        raise ValueError("Heatmap values must be finite or missing.")
    view = style(frame, caption=caption, formats=formats)
    if frame.notna().any(axis=None):
        view.background_gradient(
            cmap=_colormap(signed=limit is not None).with_extremes(bad="#F4F8FD"),
            axis=None,
            vmin=None if limit is None else -limit,
            vmax=limit,
            text_color_threshold=0.179,
        )
    return view


def predictions(fit: LinearFit | LogitFit | RobustFit | QuantileFit, cases: pd.DataFrame) -> pd.DataFrame:
    """Predict regression outcomes for a labelled set of scenarios.

    Parameters
    ----------
    fit : LinearFit, LogitFit, RobustFit or QuantileFit
        Fitted regression from ``econ.linear``, ``econ.logit``, ``econ.robust``
        or ``econ.quantile``. Each prediction uses the fitted scale and parameters.
    cases : pandas.DataFrame
        One row per case, with finite predictors in training units. Use the
        exact slope names in fitted order and omit the constant. For an
        intercept-only model supply one indexed row with no columns.

    Returns:
    -------
    pandas.DataFrame
        Original case index and point predictions in response units. Linear
        fits give a ``mean`` column, Huber fits a ``location`` column and logit
        fits a ``probability`` column in [0, 1]. Quantile fits use numeric
        quantile levels as columns, preserving crossings. For confidence
        intervals or crossing counts use ``econ.predict`` or ``econ.predict_quantile``.

    Raises:
    ------
    TypeError
        The model is unsupported, the cases are not a DataFrame or the
        predictor values or labels have incompatible types.
    ValueError
        The case matrix is empty, has invalid values or does not match the
        model's slope names and order, or the restored model is inconsistent.
    RuntimeError
        A linear predictor or its uncertainty cannot be represented.
    ModuleNotFoundError
        pandas is unavailable.

    Examples:
    --------
    >>> import pandas as pd
    >>> from finstack_quant import econ
    >>> from finstack_quant.reporting import tables
    >>> fit = econ.quantile([], [0, 1, 3, 5, 100], {"names": [], "intercept": True, "quantiles": [0.25, 0.75]})
    >>> float(tables.predictions(fit, pd.DataFrame(index=["Base"])).loc["Base", 0.75])
    5.0
    """
    import pandas as pd

    from finstack_quant import econ

    if not isinstance(cases, pd.DataFrame):
        raise TypeError("Supply cases as a pandas DataFrame with named predictor columns.")
    if len(cases.index) == 0:
        raise ValueError("Supply at least one case.")
    names = cases.columns.tolist()
    x = cases.to_numpy()
    if isinstance(fit, econ.LinearFit):
        return pd.DataFrame({"mean": econ.predict(fit, x, names)["mean"]}, index=cases.index)
    if isinstance(fit, econ.LogitFit):
        return pd.DataFrame({"probability": econ.predict_logit(fit, x, names)}, index=cases.index)
    if isinstance(fit, econ.RobustFit):
        return pd.DataFrame({"location": econ.predict_robust(fit, x, names)}, index=cases.index)
    if isinstance(fit, econ.QuantileFit):
        values = econ.predict_quantile(fit, x, names)["predictions"]
        return pd.DataFrame(values, index=pd.Index(fit.quantiles, name="quantile"), columns=cases.index).T
    raise TypeError("Expected a linear, logit, robust or quantile regression result.")
