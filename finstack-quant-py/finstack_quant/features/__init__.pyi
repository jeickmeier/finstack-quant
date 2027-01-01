"""
Feature engineering: panel-data transformations for signal research.

Bindings for the ``finstack-quant-features`` crate
(``finstack_quant.features``). Provides time-series, cross-sectional, and
pairwise transforms (z-score, rank, rolling mean, neutralization, risk-scaled
weights), a weighted average of several columns (:func:`combine_columns`) plus a general panel dispatcher :func:`transform_panel`, and the
operation selectors
:class:`TimeSeriesOp`, :class:`CrossSectionalOp`, :class:`PairwiseOp`.

Each key column (``entity``, ``order``, ``time_key``, ``groups``) takes one
representation. Strings remain opaque. Dates use ``isoformat()``. Naive
datetimes keep wall time and aware datetimes normalize to UTC. Both
use exactly nine fractional digits. Mixing these representations in a
column raises ``ValueError``, as do inexact nanoseconds, subsecond UTC
offsets and dates outside years 0001 through 9999 after normalization.
An unsupported key type raises ``TypeError``. WASM accepts only strings.

On direct Python calls ``params=None`` means omitted. In operation
mappings, omit ``params`` for defaults. Explicit null parameters are
invalid. Integer counts must be in the range 1 through 4294967295.

Examples
--------
>>> from finstack_quant.features import transform_cross_sectional
>>> transform_cross_sectional([1.0, 3.0], ["2026-01-01"] * 2, "rank")
[0.0, 1.0]
"""

from __future__ import annotations

import datetime
from collections.abc import Sequence
from typing import Any

import numpy as np
import numpy.typing as npt
import pandas as pd
import polars as pl

TransformParams = dict[str, Any]
KeyColumn = Sequence[str | datetime.date] | pd.Series | pl.Series | npt.NDArray[Any] | Any
ValueColumn = Sequence[float | None] | npt.NDArray[np.float64] | pd.Series | pl.Series | Any
ExposureColumns = Sequence[ValueColumn] | pd.DataFrame | pl.DataFrame | Any
FactorColumns = dict[str, ValueColumn] | pd.DataFrame | pl.DataFrame | Any

from finstack_quant.features._ops import (
    TimeSeriesOp as TimeSeriesOp,
    CrossSectionalOp as CrossSectionalOp,
    PairwiseOp as PairwiseOp,
)
from finstack_quant.features._transforms import (
    transform_timeseries as transform_timeseries,
    transform_cross_sectional as transform_cross_sectional,
    combine_columns as combine_columns,
    neutralize as neutralize,
    transform_timeseries_pairwise as transform_timeseries_pairwise,
    rolling_regression as rolling_regression,
    risk_scaled_weights as risk_scaled_weights,
)
from finstack_quant.features._panel import (
    PanelTransformSpec as PanelTransformSpec,
    PanelTransformResult as PanelTransformResult,
    transform_panel as transform_panel,
)

__all__ = [
    "CrossSectionalOp",
    "PairwiseOp",
    "PanelTransformResult",
    "PanelTransformSpec",
    "TimeSeriesOp",
    "combine_columns",
    "neutralize",
    "risk_scaled_weights",
    "rolling_regression",
    "transform_cross_sectional",
    "transform_panel",
    "transform_timeseries",
    "transform_timeseries_pairwise",
]
