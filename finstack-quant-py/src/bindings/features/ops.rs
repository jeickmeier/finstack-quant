//! Python enum wrappers for feature transform operation selectors.

use crate::bindings::macros::{label_enum, py_getters};
use crate::bindings::pydoc::pydoc;
use finstack_quant_features::{CrossSectionalOp, PairwiseOp, TimeSeriesOp};
use pyo3::prelude::*;

/// Define an operation wrapper and its domain-specific metadata.
macro_rules! feature_operation {
    (
        $py_type:ident, $rust_type:ident, $name:literal,
        { $( $member:ident => $variant:ident ),+ $(,)? }
    ) => {
        #[doc = pydoc!("finstack_quant.features._ops", $name)]
        #[pyclass(
            name = $name,
            module = "finstack_quant.features",
            frozen,
            eq,
            hash,
            skip_from_py_object
        )]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub struct $py_type {
            /// Inner operation.
            pub(crate) inner: $rust_type,
        }

        label_enum!(
            $py_type,
            $rust_type,
            $name,
            module = "finstack_quant.features._ops",
            from_name,
            label = |operation| Ok(operation.name()),
            { $( $member => $variant ),+ }
        );

        py_getters!($py_type |operation| {
            #[doc = pydoc!("finstack_quant.features._ops", concat!($name, ".name"))]
            name -> String = operation.inner.name();

            #[doc = pydoc!("finstack_quant.features._ops", concat!($name, ".param_keys"))]
            param_keys -> Vec<&'static str> = operation.inner.param_keys().to_vec();
        });

        #[pymethods]
        impl $py_type {
            #[doc = pydoc!("finstack_quant.features._ops", concat!($name, ".values"))]
            #[staticmethod]
            #[pyo3(text_signature = "()")]
            fn values() -> Vec<String> {
                $rust_type::values()
            }
        }
    };
}

feature_operation!(PyTimeSeriesOp, TimeSeriesOp, "TimeSeriesOp", {
    RETURNS => Returns,
    LOG_RETURNS => LogReturns,
    DIFF => Diff,
    LAG => Lag,
    ROLLING_MEAN => RollingMean,
    ROLLING_SUM => RollingSum,
    ROLLING_STD => RollingStd,
    ROLLING_MIN => RollingMin,
    ROLLING_MAX => RollingMax,
    ROLLING_ZSCORE => RollingZscore,
    ROLLING_RANK => RollingRank,
    ROLLING_QUANTILE => RollingQuantile,
    ROLLING_SKEW => RollingSkew,
    ROLLING_KURTOSIS => RollingKurtosis,
    ROLLING_SLOPE => RollingSlope,
    ROLLING_SHARPE => RollingSharpe,
    ROLLING_WINSORIZE => RollingWinsorize,
    DRAWDOWN => Drawdown,
    HAMPEL_FILTER => HampelFilter,
    EXPONENTIAL_DECAY_WEIGHTS => ExponentialDecayWeights,
    EWMA_MEAN => EwmaMean,
    EWMA_VOL => EwmaVol,
    EWMA_ZSCORE => EwmaZscore,
});

feature_operation!(PyCrossSectionalOp, CrossSectionalOp, "CrossSectionalOp", {
    ZSCORE => Zscore,
    RANK => Rank,
    PERCENTILE_RANK => PercentileRank,
    QUANTILE_BUCKET => QuantileBucket,
    DEMEAN => Demean,
    ROBUST_ZSCORE => RobustZscore,
    MINMAX_SCALE => MinmaxScale,
    CLIP => Clip,
    CLIP_BY_SIGMA => ClipBySigma,
    NORMAL_SCORE_TRANSFORM => NormalScoreTransform,
    LONG_SHORT_WEIGHTS => LongShortWeights,
    CAP_WEIGHTS => CapWeights,
    FILL_MISSING => FillMissing,
    IS_FINITE => IsFinite,
    NAN_MASK => NanMask,
    WINSORIZE => Winsorize,
});

feature_operation!(PyPairwiseOp, PairwiseOp, "PairwiseOp", {
    ROLLING_COV => RollingCov,
    ROLLING_CORR => RollingCorr,
    ROLLING_BETA => RollingBeta,
});
