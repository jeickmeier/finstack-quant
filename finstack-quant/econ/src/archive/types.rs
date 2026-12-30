use crate::{
    ArdlFit, ArdlPrediction, ArdlPredictionSpec, ArdlSpec, ArimaFit, ArimaSpec, BvarFit, BvarSpec,
    DynamicsFit, DynamicsSpec, GarchFit, GarchSpec, GeneratorFit, GeneratorSpec, KalmanFit,
    KalmanSpec, LinearFit, LinearSpec, LogitFit, LogitSpec, PcaFit, PcaSpec, Prediction,
    PreparationFit, PreparationSpec, QuantileFit, QuantilePrediction, QuantileSpec, ReportFit,
    ReportSpec, RobustFit, RobustSpec, VarFit, VarSpec, VolatilityForecast, VolatilitySpec,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A reproducible, closed request. No variant contains executable code.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StudyInput {
    /// Linear model with original design and optional prediction rows.
    Regression {
        /// Estimation options and labels in predictor order.
        spec: LinearSpec,
        /// Training predictors flattened by row, excluding the implicit constant.
        x: Vec<f64>,
        /// Response in original training order.
        y: Vec<f64>,
        /// Optional additional predictor rows in the same units and column order.
        predict: Option<Vec<f64>>,
    },
    /// Binary logit with optional out-of-sample rows.
    Logit {
        /// Estimator settings and ordered predictor labels.
        spec: LogitSpec,
        /// Training predictors by row, excluding the implicit constant.
        x: Vec<f64>,
        /// Binary responses, zero or one, in training order.
        y: Vec<f64>,
        /// Additional rows in the same units and column order, or omit for fit only.
        predict: Option<Vec<f64>>,
    },
    /// Huber regression with optional out-of-sample rows.
    Robust {
        /// Estimator settings and ordered predictor labels.
        spec: RobustSpec,
        /// Training predictors by row, excluding the implicit constant.
        x: Vec<f64>,
        /// Responses in their original units in training order.
        y: Vec<f64>,
        /// Additional rows in the same units and column order, or omit for fit only.
        predict: Option<Vec<f64>>,
    },
    /// Quantile regression with optional out-of-sample rows.
    Quantile {
        /// Estimator settings and ordered predictor labels.
        spec: QuantileSpec,
        /// Training predictors by row, excluding the implicit constant.
        x: Vec<f64>,
        /// Responses in their original units in training order.
        y: Vec<f64>,
        /// Additional rows in the same units and column order, or omit for fit only.
        predict: Option<Vec<f64>>,
    },
    /// Principal components with an optional out-of-sample projection.
    Pca {
        /// Ordered variable names, scaling and component selection.
        spec: PcaSpec,
        /// Complete training observations flattened by row.
        x: Vec<f64>,
        /// New rows to score in the original units and column order.
        project: Option<Vec<f64>>,
    },
    /// Differenced univariate model with original-scale forecasts.
    Arima {
        /// Orders, selection policy and horizon in periods.
        spec: ArimaSpec,
        /// Observed levels in chronological order before differencing.
        y: Vec<f64>,
    },
    /// Distributed lags and a conditional forecast with dated drivers.
    Ardl {
        /// Candidate lag orders, deterministic terms and driver labels.
        spec: ArdlSpec,
        /// Training drivers flattened by quarter in label order.
        x: Vec<f64>,
        /// Quarterly outcomes with unobserved entries left missing.
        y: Vec<Option<f64>>,
        /// Fiscal quarter ordinal for each training row.
        periods: Vec<i32>,
        /// Released history, driver scenario and forecast end, or omit for fit only.
        predict: Option<ArdlPredictionSpec>,
    },
    /// Gaussian state filtering, smoothing and forecasting with missing observations.
    Kalman {
        /// Initial state, system matrices and horizon in observation periods.
        spec: Box<KalmanSpec>,
        /// Chronological measurements in observation equation order, including null cells.
        y: Vec<Option<f64>>,
    },
    /// Conditional volatility with an optional future variance path.
    Garch {
        /// Variance process, mean and innovation law.
        spec: GarchSpec,
        /// Chronological returns in consistent units.
        y: Vec<f64>,
        /// Horizon, seed and simulation budget, or omit for fit only.
        forecast: Option<VolatilitySpec>,
    },
    /// Dated data container with missingness, transformations and release rules.
    Data(Box<PreparationSpec>),
    /// Reduced-form vector time series in date order.
    Series {
        /// Series labels, lag and forecast horizon.
        spec: VarSpec,
        /// Complete date-major training observations.
        x: Vec<f64>,
    },
    /// Bayesian VAR including its seeded posterior draws. Requires retain_draws.
    Posterior(Box<BvarSpec>),
    /// Structural equations with policy choices, named shocks and forecast horizon.
    Structural(Box<DynamicsSpec>),
    /// Reproducible sample design with explicit innovations or a seeded stream.
    Generator(Box<GeneratorSpec>),
    /// Fitted model and presentation choices for exact report regeneration.
    Report(Box<ReportSpec>),
}

/// Typed results reconstructed by the corresponding production operations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StudyResult {
    /// Regression diagnostics and conditional means.
    Regression {
        /// Reconstructed coefficient estimates and inference.
        fit: Box<LinearFit>,
        /// Prediction in original outcome units if requested.
        prediction: Option<Box<Prediction>>,
    },
    /// Binary logit estimates, diagnostics and predictions.
    Logit {
        /// Fitted coefficients and inference under the original settings.
        fit: Box<LogitFit>,
        /// Conditional probabilities in prediction row order.
        prediction: Option<Vec<f64>>,
    },
    /// Huber regression estimates, diagnostics and predictions.
    Robust {
        /// Fitted coefficients and inference under the original settings.
        fit: Box<RobustFit>,
        /// Fitted conditional locations in prediction row order.
        prediction: Option<Vec<f64>>,
    },
    /// Quantile regression estimates, diagnostics and predictions.
    Quantile {
        /// Fitted coefficients and inference under the original settings.
        fit: Box<QuantileFit>,
        /// Conditional quantile paths and crossing count.
        prediction: Option<Box<QuantilePrediction>>,
    },
    /// Principal components and scores on additional rows.
    Pca {
        /// Reconstructed training scores, loadings and diagnostics.
        fit: Box<PcaFit>,
        /// Projected scores by new observation and retained component.
        projection: Option<Vec<Vec<f64>>>,
    },
    /// Selected model, innovation diagnostics and forecast moments in levels.
    Arima(Box<ArimaFit>),
    /// Selected distributed lag equation and optional conditional forecasts.
    Ardl {
        /// Coefficients and candidate diagnostics in the estimation sample.
        fit: Box<ArdlFit>,
        /// Projected outcomes indexed by fiscal quarter.
        prediction: Option<Box<ArdlPrediction>>,
    },
    /// Gaussian likelihood, state estimates and forecast distributions.
    Kalman(Box<KalmanFit>),
    /// Conditional volatility diagnostics and optional forecast.
    Garch {
        /// Parameters, residual diagnostics and one-step variance.
        fit: Box<GarchFit>,
        /// Future one-period variances and volatilities by horizon.
        forecast: Option<Box<VolatilityForecast>>,
    },
    /// Aligned panel, masks, units and transformation history.
    Data(Box<PreparationFit>),
    /// VAR forecasts, diagnostics and impulse responses.
    Series(Box<VarFit>),
    /// Posterior summaries and verified draw paths.
    Posterior(Box<BvarFit>),
    /// Recompiled policy, shock effects and forecasts.
    Structural(Box<DynamicsFit>),
    /// Generated observations, innovation rows and known truths.
    Generator(Box<GeneratorFit>),
    /// Reconstructed model report.
    Report(Box<ReportFit>),
}

/// One named component in an ordered study.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudyEntry {
    /// Unique ASCII identifier up to 128 bytes using letters, digits, underscore, hyphen and dot.
    pub key: String,
    /// Full inputs for the production operation.
    pub input: StudyInput,
    /// User functions used externally in preparing inputs. Every label must
    /// reference a declared external function dependency. No code is loaded.
    #[serde(default)]
    pub functions: Vec<String>,
}

/// A selected input and its validated result.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudyRecord {
    /// Original typed request including its key.
    pub entry: StudyEntry,
    /// Reconstructed result in the same family.
    pub result: StudyResult,
}

/// External software or function used by the study author.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudyDependency {
    /// Unique software or function identifier.
    pub name: String,
    /// Pinned release or revision identifier.
    pub version: String,
    /// Lowercase hexadecimal SHA-256 of the dependency source.
    pub sha256: String,
    /// True for user functions executed outside Quant.
    #[serde(default)]
    pub external_function: bool,
}

/// External source supplied for fingerprinting, never interpreted or embedded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudySource {
    /// Unique source identifier.
    pub name: String,
    /// Exact source or data file content.
    pub bytes: Vec<u8>,
}

/// Identity of a source outside the archive.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudyFingerprint {
    /// External source identifier.
    pub name: String,
    /// Lowercase hexadecimal SHA-256 of the supplied bytes.
    pub sha256: String,
}

/// Operations on a self-contained archive. Filesystem paths are never decoded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StudyArchiveSpec {
    /// Validate inputs and write a new archive.
    Pack {
        /// Short nonempty study name.
        name: String,
        /// Ordered study members, one to 256.
        entries: Vec<StudyEntry>,
        /// Optional independent zlib stream per record. Defaults to false.
        #[serde(default)]
        compress: bool,
        /// Caller timestamp, omitted for byte-reproducible studies.
        timestamp: Option<String>,
        /// Optional source bytes to fingerprint.
        #[serde(default)]
        sources: Vec<StudySource>,
        /// External package and function records in declaration order.
        #[serde(default)]
        dependencies: Vec<StudyDependency>,
    },
    /// Verify the index and stored bytes, then reconstruct only the selected keys.
    Read {
        /// Complete Quant archive, maximum 16 MiB.
        bytes: Vec<u8>,
        /// Unique keys in requested order. Omit for all, supply an empty list for inspection.
        keys: Option<Vec<String>>,
    },
    /// Compare logical directory contents without decoding the draws.
    Compare {
        /// Reference archive.
        bytes: Vec<u8>,
        /// Second archive. Compression settings do not affect the comparison.
        other: Vec<u8>,
        /// Include timestamp differences. Defaults to false.
        #[serde(default)]
        timestamps: bool,
    },
    /// Compare supplied data and options to the stored provenance.
    Verify {
        /// Archive to check.
        bytes: Vec<u8>,
        /// Inputs available to the verifier. Omitted keys are reported separately.
        #[serde(default)]
        entries: Vec<StudyEntry>,
        /// External sources available to the verifier.
        #[serde(default)]
        sources: Vec<StudySource>,
    },
}

/// Production operation associated with one payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StudyMethod {
    /// Ordinary or weighted least squares.
    Regression,
    /// Binary logit.
    Logit,
    /// Huber regression.
    Robust,
    /// Quantile regression.
    Quantile,
    /// Principal components.
    Pca,
    /// Univariate autoregressive integrated moving average model.
    Arima,
    /// Distributed lag regression.
    Ardl,
    /// Gaussian state-space filtering and smoothing.
    Kalman,
    /// Conditional volatility estimation.
    Garch,
    /// Dated sample preparation.
    Data,
    /// Vector autoregression.
    Series,
    /// Bayesian VAR with draws.
    Posterior,
    /// Linear structural policy and dynamics.
    Structural,
    /// Sample generation.
    Generator,
    /// Diagnostic report.
    Report,
}

/// Counts, order, options and content fingerprints for one operation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudyDescriptor {
    /// Unique directory key.
    pub key: String,
    /// Closed payload type.
    pub method: StudyMethod,
    /// Revision of this family's replay contract.
    pub method_version: u32,
    /// Source dimensions in operation-specific order, including retained draws when applicable.
    pub shape: Vec<usize>,
    /// Input column or structural variable order.
    pub order: Vec<String>,
    /// Random stream seed in decimal notation when used.
    pub seed: Option<String>,
    /// Compact JSON representation of the estimation or replay options.
    pub settings: String,
    /// Named user functions, all declared externally.
    pub functions: Vec<String>,
    /// SHA-256 of the data portion of the request.
    pub data_sha256: String,
    /// SHA-256 of the complete typed request excluding its directory key.
    pub specification_sha256: String,
    /// True for completed validated production operations.
    pub completed: bool,
}

/// A payload's address and integrity checks relative to the payload area.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudyMember {
    /// Logical request description.
    pub descriptor: StudyDescriptor,
    /// Byte position from the end of the manifest.
    pub offset: usize,
    /// Exact stored byte count.
    pub length: usize,
    /// Exact uncompressed byte count.
    pub expanded: usize,
    /// SHA-256 of the stored block, checked even on inspection.
    pub stored_sha256: String,
    /// SHA-256 of the uncompressed canonical record.
    pub sha256: String,
}

/// Versioned provenance manifest and ordered key directory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudyManifest {
    /// Native Quant archive version.
    pub version: u32,
    /// Exact econometrics crate release required for replay.
    pub quant_version: String,
    /// User-assigned study name.
    pub name: String,
    /// Optional user-supplied timestamp.
    pub timestamp: Option<String>,
    /// True if each block uses an independent zlib stream.
    pub compressed: bool,
    /// Fingerprints of external source files.
    pub sources: Vec<StudyFingerprint>,
    /// External dependencies and function identities.
    pub dependencies: Vec<StudyDependency>,
    /// Logical and physical directory entries in original study order.
    pub members: Vec<StudyMember>,
}

/// A difference at a specific location in the study.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudyDifference {
    /// Key, source or study-level location.
    pub location: String,
    /// Changed field name.
    pub field: String,
    /// Reference value in compact JSON.
    pub expected: String,
    /// Supplied value in compact JSON.
    pub actual: String,
}

/// Portable recipes for replaying a study saved as study.fqs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudyRecipes {
    /// Rust application using finstack-quant-econ.
    pub rust: String,
    /// Python script using finstack_quant.econ.
    pub python: String,
    /// ECMAScript module for an HTTP-served Quant WASM application.
    pub wasm: String,
}

/// Directory and results for a native Quant study.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudyArchiveFit {
    /// Complete archive on pack only. Reads return an empty array.
    pub bytes: Vec<u8>,
    /// Directory keys in stored order.
    pub keys: Vec<String>,
    /// Validated, typed manifest of the reference archive.
    pub manifest: StudyManifest,
    /// Canonical compact JSON manifest.
    pub json: String,
    /// TOML representation of the same metadata.
    pub toml: String,
    /// Selected records in requested order, empty outside read operations.
    pub records: Vec<StudyRecord>,
    /// Missing input locations, reported separately from unequal values.
    pub missing: Vec<String>,
    /// Changed or unexpected inputs.
    pub differences: Vec<StudyDifference>,
    /// Fixed replay recipes that never interpolate untrusted text.
    pub examples: StudyRecipes,
}
