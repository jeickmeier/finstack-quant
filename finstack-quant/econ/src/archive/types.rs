//! Portable requests, replay results and provenance for [`crate::study_archive()`].
//!
//! Member keys identify operations independently of the caller's read order.
//! Each entry describes how to rebuild the result. External sources contribute
//! fingerprints only and external functions are never executed on replay.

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
///
/// Include the original estimation data and the exact model settings.
/// [`crate::study_archive()`] executes each member during packing and
/// reconstructs selected results on read. Optional new rows must follow
/// the same variable order and scale as the training design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StudyInput {
    /// Linear model with original design and optional prediction rows.
    Regression {
        /// Estimation options and labels in predictor order.
        spec: LinearSpec,
        /// Training predictors flattened by row, excluding the implicit constant.
        x: Vec<f64>,
        /// One response in original units per training row, in design order.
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
        /// New rows to score in original units and column order, or omit for training only.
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
        /// Chronological returns in a single scale. Forecast variances use its square.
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
        /// Complete training data flattened by date, then by series in `spec.names` order.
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
/// Optional predictions and projections are present only when the matching
/// [`StudyInput`] requested them. A replay failure aborts the read.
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
        /// Probability of outcome one per new predictor row. Absent if
        /// no logit prediction rows were requested.
        prediction: Option<Vec<f64>>,
    },
    /// Huber regression estimates, diagnostics and predictions.
    Robust {
        /// Fitted coefficients and inference under the original settings.
        fit: Box<RobustFit>,
        /// Conditional locations in response units, in new predictor row
        /// order. Absent for a training-only request.
        prediction: Option<Vec<f64>>,
    },
    /// Quantile regression estimates, diagnostics and predictions.
    Quantile {
        /// Fitted coefficients and inference under the original settings.
        fit: Box<QuantileFit>,
        /// Responses in original units by quantile then new observation,
        /// with the crossing count. Absent without new predictor rows.
        prediction: Option<Box<QuantilePrediction>>,
    },
    /// Principal components and scores on additional rows.
    Pca {
        /// Reconstructed training scores, loadings and diagnostics.
        fit: Box<PcaFit>,
        /// Scores by new observation then retained component using the
        /// training transformation. Absent when `project` was omitted.
        projection: Option<Vec<Vec<f64>>>,
    },
    /// Selected model, innovation diagnostics and forecast moments in levels.
    Arima(Box<ArimaFit>),
    /// Selected distributed lag equation and optional conditional forecasts.
    Ardl {
        /// Coefficients and candidate diagnostics in the estimation sample.
        fit: Box<ArdlFit>,
        /// Conditional outcomes in response units by fiscal quarter.
        /// Absent without a dated prediction request.
        prediction: Option<Box<ArdlPrediction>>,
    },
    /// Gaussian likelihood, state estimates and forecast distributions.
    Kalman(Box<KalmanFit>),
    /// Conditional volatility diagnostics and optional forecast.
    Garch {
        /// Parameters, residual diagnostics and one-step variance.
        fit: Box<GarchFit>,
        /// One-period variances in squared return units and volatilities in
        /// return units by horizon. Absent when `forecast` was omitted.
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
    /// Unique nonempty ASCII identifier up to 128 bytes using letters, digits,
    /// underscore, hyphen and dot. The keys `.` and `..` are reserved.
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
    /// Unique dependency identifier following the [`StudyEntry::key`] rules.
    pub name: String,
    /// Pinned nonblank release or revision, at most 256 bytes without control characters.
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
    /// Unique source identifier following the [`StudyEntry::key`] rules.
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
///
/// All input archives must be complete FQS1 byte sequences up to 16 MiB
/// from the same econometrics crate release. See [`crate::study_archive()`]
/// for inspection and replay examples.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StudyArchiveSpec {
    /// Validate inputs and write a new archive.
    Pack {
        /// Nonblank study label of at most 256 bytes without control characters.
        name: String,
        /// One to 256 members with unique keys. Entry order fixes the
        /// directory order and default replay sequence.
        entries: Vec<StudyEntry>,
        /// Optional independent zlib stream per record. Defaults to false.
        #[serde(default)]
        compress: bool,
        /// Optional timestamp label, at most 256 bytes, nonblank and free of
        /// control characters. Omit to avoid run-specific timestamps.
        timestamp: Option<String>,
        /// Source files to fingerprint in order, empty by default. Only their
        /// names and hashes enter the manifest.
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
        /// Reference FQS1 archive whose manifest supplies the expected values.
        bytes: Vec<u8>,
        /// Second archive. Compression settings do not affect the comparison.
        other: Vec<u8>,
        /// Include timestamp differences. Defaults to false.
        #[serde(default)]
        timestamps: bool,
    },
    /// Compare supplied data and options to the stored provenance.
    Verify {
        /// FQS1 archive whose descriptors and source hashes supply the expected values.
        bytes: Vec<u8>,
        /// Available requests keyed as in the reference study. The default
        /// empty list marks every original key missing. When all keys are
        /// supplied, verification also compares their order.
        #[serde(default)]
        entries: Vec<StudyEntry>,
        /// External sources matched by name and hashed over the exact bytes.
        /// Defaults to empty. Any omitted source appears in `missing`.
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
    /// Revision of this family's replay contract. Only revision 1 is accepted.
    pub method_version: u32,
    /// Dimensions of the source request, before any release filtering.
    /// Regression variants use rows and slope labels. PCA, ARDL and VAR use
    /// rows and columns. Data counts all source columns, even with a selection.
    /// Kalman uses periods, measurements and states. Posterior uses dates,
    /// variables and draws. Structural uses innovation count, variables,
    /// shocks and horizon. Generator counts observations after burn-in.
    /// ARIMA and GARCH record only the series length. Reports use the
    /// model's row count and the length of its archived label axis.
    pub shape: Vec<usize>,
    /// Ordered input labels or structural variables. Data records the selected
    /// source names before renaming. Empty for Kalman, generator, ARIMA and GARCH.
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
    /// Zero-based byte offset from the end of the encoded manifest.
    pub offset: usize,
    /// Length on disk, including compression when enabled.
    pub length: usize,
    /// Expected length after expansion, checked before accepting the record.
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
    /// FQS1 archive format version. Only version 1 is accepted.
    pub version: u32,
    /// Exact econometrics crate release required to open or validate the
    /// archive, including inspection, comparison, verification and replay.
    pub quant_version: String,
    /// User-assigned study name.
    pub name: String,
    /// Caller-supplied timestamp label, absent when omitted at pack time.
    pub timestamp: Option<String>,
    /// True if each block uses an independent zlib stream.
    pub compressed: bool,
    /// Source names and digests in declaration order, empty without external files.
    pub sources: Vec<StudyFingerprint>,
    /// Pinned dependency versions and external function identities in declaration order.
    pub dependencies: Vec<StudyDependency>,
    /// Logical and physical directory entries in original study order.
    pub members: Vec<StudyMember>,
}

/// A difference at a specific location in the study.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudyDifference {
    /// Member key, `source/<name>` or `study` for directory-level differences.
    pub location: String,
    /// Field that differed at this location, such as `shape` or `data_sha256`.
    pub field: String,
    /// Reference value in compact JSON.
    pub expected: String,
    /// Supplied value in compact JSON.
    pub actual: String,
}

/// Portable recipes for replaying a trusted, size-bounded file named `study.fqs`.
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

/// Portable directory and operation-specific results from [`crate::study_archive()`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StudyArchiveFit {
    /// Complete archive on pack only. Reads return an empty array.
    pub bytes: Vec<u8>,
    /// All directory keys in stored order, even for a partial read.
    pub keys: Vec<String>,
    /// Validated, typed manifest of the reference archive.
    pub manifest: StudyManifest,
    /// Canonical compact JSON manifest.
    pub json: String,
    /// TOML representation of the same metadata.
    pub toml: String,
    /// Selected records in requested order, empty outside read operations.
    pub records: Vec<StudyRecord>,
    /// Required keys or `source/<name>` locations omitted during verification.
    pub missing: Vec<String>,
    /// Field differences and unexpected inputs. An empty list alone cannot
    /// establish a match when [`Self::missing`] is nonempty.
    pub differences: Vec<StudyDifference>,
    /// Fixed replay recipes that never interpolate untrusted text.
    pub examples: StudyRecipes,
}
