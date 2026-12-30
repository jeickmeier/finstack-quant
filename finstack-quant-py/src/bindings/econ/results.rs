//! Typed results for the econometric estimators that own a chart or a chartable fit.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_econ as econ;
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.econ._results", "LinearFit")]
#[pyclass(name = "LinearFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyLinearFit {
    pub(super) inner: econ::LinearFit,
}

serde_repr!(PyLinearFit, "LinearFit");
wire_methods!(
    PyLinearFit,
    econ::LinearFit,
    "LinearFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyLinearFit("LinearFit", module = "finstack_quant.econ._results") | s | {
        cluster_count = &s.inner.cluster_count;
        coefficients = &s.inner.coefficients;
        cooks_distance = &s.inner.cooks_distance;
        covariance = &s.inner.covariance;
        cutoff = &s.inner.cutoff;
        design = &s.inner.design;
        intersection_count = &s.inner.intersection_count;
        level = &s.inner.level;
        leverage = &s.inner.leverage;
        lower = &s.inner.lower;
        method = &s.inner.method;
        n_obs = &s.inner.n_obs;
        names = &s.inner.names;
        negligible_residuals = &s.inner.negligible_residuals;
        other_cluster_count = &s.inner.other_cluster_count;
        p_values = &s.inner.p_values;
        rank = &s.inner.rank;
        reference_df = &s.inner.reference_df;
        residual_df = &s.inner.residual_df;
        residuals = &s.inner.residuals;
        rows = &s.inner.rows;
        rss = &s.inner.rss;
        statistics = &s.inner.statistics;
        std_errors = &s.inner.std_errors;
        upper = &s.inner.upper;
        warnings = &s.inner.warnings;
        weighted = &s.inner.weighted;
    }
);
plot_accessor!(
    PyLinearFit,
    "LinearFit",
    module = "finstack_quant.econ._results"
);
impl PyLinearFit {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&econ::coefficient_table(&self.inner).map_err(core_to_py)?)
    }
}
tabular_methods!(
    PyLinearFit,
    "LinearFit",
    module = "finstack_quant.econ._results"
);

#[doc = pydoc!("finstack_quant.econ._results", "IvFit")]
#[pyclass(name = "IvFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyIvFit {
    pub(super) inner: econ::IvFit,
}

serde_repr!(PyIvFit, "IvFit");
wire_methods!(
    PyIvFit,
    econ::IvFit,
    "IvFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyIvFit("IvFit", module = "finstack_quant.econ._results") | s | {
        first_stage = &s.inner.first_stage;
        panel = &s.inner.panel;
        partial_r_squared = &s.inner.partial_r_squared;
    }
);
py_getters!(PyIvFit("IvFit", module = "finstack_quant.econ._results") |s| {
    fit -> PyLinearFit = PyLinearFit {inner: s.inner.fit.clone()};
});
plot_accessor!(PyIvFit, "IvFit", module = "finstack_quant.econ._results");
impl PyIvFit {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&econ::coefficient_table(&self.inner.fit).map_err(core_to_py)?)
    }
}
tabular_methods!(PyIvFit, "IvFit", module = "finstack_quant.econ._results");

#[doc = pydoc!("finstack_quant.econ._results", "FeFit")]
#[pyclass(name = "FeFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyFeFit {
    pub(super) inner: econ::FeFit,
}

serde_repr!(PyFeFit, "FeFit");
wire_methods!(
    PyFeFit,
    econ::FeFit,
    "FeFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyFeFit("FeFit", module = "finstack_quant.econ._results") | s | {
        entities = &s.inner.entities;
        panel = &s.inner.panel;
        periods = &s.inner.periods;
        residual_tolerances = &s.inner.residual_tolerances;
    }
);
py_getters!(PyFeFit("FeFit", module = "finstack_quant.econ._results") |s| {
    fit -> PyLinearFit = PyLinearFit {inner: s.inner.fit.clone()};
});
plot_accessor!(PyFeFit, "FeFit", module = "finstack_quant.econ._results");
impl PyFeFit {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&econ::coefficient_table(&self.inner.fit).map_err(core_to_py)?)
    }
}
tabular_methods!(PyFeFit, "FeFit", module = "finstack_quant.econ._results");

#[doc = pydoc!("finstack_quant.econ._results", "RollingFit")]
#[pyclass(name = "RollingFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyRollingFit {
    pub(super) inner: econ::RollingFit,
}

serde_repr!(PyRollingFit, "RollingFit");
wire_methods!(
    PyRollingFit,
    econ::RollingFit,
    "RollingFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyRollingFit("RollingFit", module = "finstack_quant.econ._results") | s | {
        coefficients = &s.inner.coefficients;
        end_periods = &s.inner.end_periods;
        level = &s.inner.level;
        lower = &s.inner.lower;
        names = &s.inner.names;
        std_errors = &s.inner.std_errors;
        upper = &s.inner.upper;
    }
);
plot_accessor!(
    PyRollingFit,
    "RollingFit",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PyRollingFit,
    "RollingFit",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "CorrelogramFit")]
#[pyclass(name = "CorrelogramFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyCorrelogramFit {
    pub(super) inner: econ::CorrelogramFit,
}

serde_repr!(PyCorrelogramFit, "CorrelogramFit");
wire_methods!(
    PyCorrelogramFit,
    econ::CorrelogramFit,
    "CorrelogramFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyCorrelogramFit("CorrelogramFit", module = "finstack_quant.econ._results") | s | {
        acf = &s.inner.acf;
        autocovariance = &s.inner.autocovariance;
        bandwidth = &s.inner.bandwidth;
        cross_correlation = &s.inner.cross_correlation;
        demean = &s.inner.demean;
        df = &s.inner.df;
        kernel = &s.inner.kernel;
        ljung_box = &s.inner.ljung_box;
        long_run_covariance = &s.inner.long_run_covariance;
        n_obs = &s.inner.n_obs;
        p_value = &s.inner.p_value;
        pacf = &s.inner.pacf;
        pair_counts = &s.inner.pair_counts;
        unavailable = &s.inner.unavailable;
    }
);
plot_accessor!(
    PyCorrelogramFit,
    "CorrelogramFit",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PyCorrelogramFit,
    "CorrelogramFit",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "DidFit")]
#[pyclass(name = "DidFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyDidFit {
    pub(super) inner: econ::DidFit,
}

serde_repr!(PyDidFit, "DidFit");
wire_methods!(
    PyDidFit,
    econ::DidFit,
    "DidFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyDidFit("DidFit", module = "finstack_quant.econ._results") | s | {
        cells = &s.inner.cells;
        controls = &s.inner.controls;
        covariance = &s.inner.covariance;
        events = &s.inner.events;
        level = &s.inner.level;
        names = &s.inner.names;
        observations = &s.inner.observations;
        simple = &s.inner.simple;
        units = &s.inner.units;
    }
);
plot_accessor!(PyDidFit, "DidFit", module = "finstack_quant.econ._results");
tabular_methods!(
    PyDidFit,
    "DidFit",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "GarchFit")]
#[pyclass(name = "GarchFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyGarchFit {
    pub(super) inner: econ::GarchFit,
}

serde_repr!(PyGarchFit, "GarchFit");
wire_methods!(
    PyGarchFit,
    econ::GarchFit,
    "GarchFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyGarchFit("GarchFit", module = "finstack_quant.econ._results") | s | {
        alpha = &s.inner.alpha;
        beta = &s.inner.beta;
        gamma = &s.inner.gamma;
        iterations = &s.inner.iterations;
        log_likelihood = &s.inner.log_likelihood;
        mean = &s.inner.mean;
        n_obs = &s.inner.n_obs;
        names = &s.inner.names;
        next_variance = &s.inner.next_variance;
        nu = &s.inner.nu;
        omega = &s.inner.omega;
        persistence = &s.inner.persistence;
        spec = &s.inner.spec;
        standardized_residuals = &s.inner.standardized_residuals;
        std_errors = &s.inner.std_errors;
        variance = &s.inner.variance;
    }
);
plot_accessor!(
    PyGarchFit,
    "GarchFit",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PyGarchFit,
    "GarchFit",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "RegimeFit")]
#[pyclass(name = "RegimeFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyRegimeFit {
    pub(super) inner: econ::RegimeFit,
}

serde_repr!(PyRegimeFit, "RegimeFit");
wire_methods!(
    PyRegimeFit,
    econ::RegimeFit,
    "RegimeFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyRegimeFit("RegimeFit", module = "finstack_quant.econ._results") | s | {
        coefficients = &s.inner.coefficients;
        durations = &s.inner.durations;
        filtered = &s.inner.filtered;
        first = &s.inner.first;
        iterations = &s.inner.iterations;
        log_likelihood = &s.inner.log_likelihood;
        means = &s.inner.means;
        predicted = &s.inner.predicted;
        smoothed = &s.inner.smoothed;
        terms = &s.inner.terms;
        train_rows = &s.inner.train_rows;
        transition = &s.inner.transition;
        variances = &s.inner.variances;
    }
);
plot_accessor!(
    PyRegimeFit,
    "RegimeFit",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PyRegimeFit,
    "RegimeFit",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "PcaFit")]
#[pyclass(name = "PcaFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyPcaFit {
    pub(super) inner: econ::PcaFit,
}

serde_repr!(PyPcaFit, "PcaFit");
wire_methods!(
    PyPcaFit,
    econ::PcaFit,
    "PcaFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyPcaFit("PcaFit", module = "finstack_quant.econ._results") | s | {
        center_offsets = &s.inner.center_offsets;
        center_origins = &s.inner.center_origins;
        components = &s.inner.components;
        eigenvalues = &s.inner.eigenvalues;
        explained_variance = &s.inner.explained_variance;
        loadings = &s.inner.loadings;
        means = &s.inner.means;
        n_obs = &s.inner.n_obs;
        names = &s.inner.names;
        rank = &s.inner.rank;
        residuals = &s.inner.residuals;
        scales = &s.inner.scales;
        scores = &s.inner.scores;
        singular_values = &s.inner.singular_values;
        standardize = &s.inner.standardize;
    }
);
plot_accessor!(PyPcaFit, "PcaFit", module = "finstack_quant.econ._results");
tabular_methods!(
    PyPcaFit,
    "PcaFit",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "KalmanFit")]
#[pyclass(name = "KalmanFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyKalmanFit {
    pub(super) inner: econ::KalmanFit,
}

serde_repr!(PyKalmanFit, "KalmanFit");
wire_methods!(
    PyKalmanFit,
    econ::KalmanFit,
    "KalmanFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyKalmanFit("KalmanFit", module = "finstack_quant.econ._results") | s | {
        filtered_covariance = &s.inner.filtered_covariance;
        filtered_mean = &s.inner.filtered_mean;
        forecast_covariance = &s.inner.forecast_covariance;
        forecast_mean = &s.inner.forecast_mean;
        log_likelihood = &s.inner.log_likelihood;
        observed = &s.inner.observed;
        periods = &s.inner.periods;
        predicted_covariance = &s.inner.predicted_covariance;
        predicted_mean = &s.inner.predicted_mean;
        series = &s.inner.series;
        smoothed_covariance = &s.inner.smoothed_covariance;
        smoothed_mean = &s.inner.smoothed_mean;
        states = &s.inner.states;
    }
);
plot_accessor!(
    PyKalmanFit,
    "KalmanFit",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PyKalmanFit,
    "KalmanFit",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "ArimaFit")]
#[pyclass(name = "ArimaFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyArimaFit {
    pub(super) inner: econ::ArimaFit,
}

serde_repr!(PyArimaFit, "ArimaFit");
wire_methods!(
    PyArimaFit,
    econ::ArimaFit,
    "ArimaFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyArimaFit("ArimaFit", module = "finstack_quant.econ._results") | s | {
        aic = &s.inner.aic;
        ar_radius = &s.inner.ar_radius;
        bic = &s.inner.bic;
        bic_by_order = &s.inner.bic_by_order;
        coefficients = &s.inner.coefficients;
        forecast_variance = &s.inner.forecast_variance;
        forecasts = &s.inner.forecasts;
        innovations = &s.inner.innovations;
        iterations = &s.inner.iterations;
        ma_radius = &s.inner.ma_radius;
        n_obs = &s.inner.n_obs;
        p = &s.inner.p;
        spec = &s.inner.spec;
        variance = &s.inner.variance;
    }
);
plot_accessor!(
    PyArimaFit,
    "ArimaFit",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PyArimaFit,
    "ArimaFit",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "VarFit")]
#[pyclass(name = "VarFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyVarFit {
    pub(super) inner: econ::VarFit,
}

serde_repr!(PyVarFit, "VarFit");
wire_methods!(
    PyVarFit,
    econ::VarFit,
    "VarFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyVarFit("VarFit", module = "finstack_quant.econ._results") | s | {
        coefficients = &s.inner.coefficients;
        covariance = &s.inner.covariance;
        deterministic = &s.inner.deterministic;
        fevd = &s.inner.fevd;
        fitted = &s.inner.fitted;
        forecast_covariance = &s.inner.forecast_covariance;
        forecasts = &s.inner.forecasts;
        granger = &s.inner.granger;
        history = &s.inner.history;
        initial = &s.inner.initial;
        innovations = &s.inner.innovations;
        irf = &s.inner.irf;
        n_obs = &s.inner.n_obs;
        shocks = &s.inner.shocks;
        spec = &s.inner.spec;
        spectral_radius = &s.inner.spectral_radius;
        stable = &s.inner.stable;
    }
);
plot_accessor!(PyVarFit, "VarFit", module = "finstack_quant.econ._results");
tabular_methods!(
    PyVarFit,
    "VarFit",
    module = "finstack_quant.econ._results",
    table = to_fevd_table
);

#[doc = pydoc!("finstack_quant.econ._results", "ForecastEvaluation")]
#[pyclass(
    name = "ForecastEvaluation",
    module = "finstack_quant.econ",
    frozen,
    eq
)]
#[derive(PartialEq)]
pub(super) struct PyForecastEvaluation {
    pub(super) inner: econ::ForecastEvaluation,
}

serde_repr!(PyForecastEvaluation, "ForecastEvaluation");
wire_methods!(
    PyForecastEvaluation,
    econ::ForecastEvaluation,
    "ForecastEvaluation",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyForecastEvaluation(
        "ForecastEvaluation",
        module = "finstack_quant.econ._results"
    ) | s
        | {
            as_of = &s.inner.as_of;
            bootstrap = &s.inner.bootstrap;
            cohorts = &s.inner.cohorts;
            counts = &s.inner.counts;
            excluded = &s.inner.excluded;
            loss = &s.inner.loss;
            matched = &s.inner.matched;
            models = &s.inner.models;
            policy = &s.inner.policy;
            rows = &s.inner.rows;
        }
);
py_getters!(PyForecastEvaluation("ForecastEvaluation", module = "finstack_quant.econ._results") |s| {
    summaries -> Vec<PyForecastSummary> = s.inner.summaries.iter().cloned().map(|inner|PyForecastSummary{inner}).collect();
});
plot_accessor!(
    PyForecastEvaluation,
    "ForecastEvaluation",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PyForecastEvaluation,
    "ForecastEvaluation",
    module = "finstack_quant.econ._results",
    table = to_scores_table
);

#[pymethods]
impl PyForecastEvaluation {
    #[doc = pydoc!("finstack_quant.econ._results", "ForecastEvaluation.to_errors_table")]
    fn to_errors_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_errors_table().map_err(core_to_py)?)
    }
}

#[doc = pydoc!("finstack_quant.econ._results", "ForecastExplanation")]
#[pyclass(
    name = "ForecastExplanation",
    module = "finstack_quant.econ",
    frozen,
    eq
)]
#[derive(PartialEq)]
pub(super) struct PyForecastExplanation {
    pub(super) inner: econ::ForecastExplanation,
}

serde_repr!(PyForecastExplanation, "ForecastExplanation");
wire_methods!(
    PyForecastExplanation,
    econ::ForecastExplanation,
    "ForecastExplanation",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyForecastExplanation(
        "ForecastExplanation",
        module = "finstack_quant.econ._results"
    ) | s
        | {
            contributions = &s.inner.contributions;
            decision = &s.inner.decision;
            error = &s.inner.error;
            forecast = &s.inner.forecast;
            period = &s.inner.period;
            target = &s.inner.target;
            update = &s.inner.update;
        }
);
plot_accessor!(
    PyForecastExplanation,
    "ForecastExplanation",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PyForecastExplanation,
    "ForecastExplanation",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "DecompositionFit")]
#[pyclass(name = "DecompositionFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyDecompositionFit {
    pub(super) inner: econ::DecompositionFit,
}

serde_repr!(PyDecompositionFit, "DecompositionFit");
wire_methods!(
    PyDecompositionFit,
    econ::DecompositionFit,
    "DecompositionFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyDecompositionFit("DecompositionFit", module = "finstack_quant.econ._results") | s | {
        base_output = &s.inner.base_output;
        change = &s.inner.change;
        current_output = &s.inner.current_output;
        destination = &s.inner.destination;
        factors = &s.inner.factors;
        final_demand = &s.inner.final_demand;
        level = &s.inner.level;
        method = &s.inner.method;
        mix = &s.inner.mix;
        residual = &s.inner.residual;
        sectors = &s.inner.sectors;
        technology = &s.inner.technology;
    }
);
plot_accessor!(
    PyDecompositionFit,
    "DecompositionFit",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PyDecompositionFit,
    "DecompositionFit",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "SignalStudy")]
#[pyclass(name = "SignalStudy", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PySignalStudy {
    pub(super) inner: econ::SignalStudy,
}

serde_repr!(PySignalStudy, "SignalStudy");
wire_methods!(
    PySignalStudy,
    econ::SignalStudy,
    "SignalStudy",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PySignalStudy("SignalStudy", module = "finstack_quant.econ._results") | s | {
        delays = &s.inner.delays;
        horizon = &s.inner.horizon;
        spec = &s.inner.spec;
    }
);
plot_accessor!(
    PySignalStudy,
    "SignalStudy",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PySignalStudy,
    "SignalStudy",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "SpreadStudy")]
#[pyclass(name = "SpreadStudy", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PySpreadStudy {
    pub(super) inner: econ::SpreadStudy,
}

serde_repr!(PySpreadStudy, "SpreadStudy");
wire_methods!(
    PySpreadStudy,
    econ::SpreadStudy,
    "SpreadStudy",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PySpreadStudy("SpreadStudy", module = "finstack_quant.econ._results") | s | {
        engle_granger = &s.inner.engle_granger;
        holdout = &s.inner.holdout;
        holdout_spread = &s.inner.holdout_spread;
        holdout_z_scores = &s.inner.holdout_z_scores;
        johansen = &s.inner.johansen;
        spec = &s.inner.spec;
        training_mean = &s.inner.training_mean;
        training_spread = &s.inner.training_spread;
        training_std = &s.inner.training_std;
        weights = &s.inner.weights;
    }
);
plot_accessor!(
    PySpreadStudy,
    "SpreadStudy",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PySpreadStudy,
    "SpreadStudy",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "RiskReplay")]
#[pyclass(name = "RiskReplay", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyRiskReplay {
    pub(super) inner: econ::RiskReplay,
}

serde_repr!(PyRiskReplay, "RiskReplay");
wire_methods!(
    PyRiskReplay,
    econ::RiskReplay,
    "RiskReplay",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyRiskReplay("RiskReplay", module = "finstack_quant.econ._results") | s | {
        backtest = &s.inner.backtest;
        failed = &s.inner.failed;
        forecasts = &s.inner.forecasts;
    }
);
plot_accessor!(
    PyRiskReplay,
    "RiskReplay",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PyRiskReplay,
    "RiskReplay",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "ForecastSummary")]
#[pyclass(name = "ForecastSummary", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyForecastSummary {
    pub(super) inner: econ::ForecastSummary,
}

serde_repr!(PyForecastSummary, "ForecastSummary");
wire_methods!(
    PyForecastSummary,
    econ::ForecastSummary,
    "ForecastSummary",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyForecastSummary("ForecastSummary", module = "finstack_quant.econ._results") | s | {
        cohort = &s.inner.cohort;
        comparisons = &s.inner.comparisons;
        excluded = &s.inner.excluded;
        horizon = &s.inner.horizon;
        inference_unavailable = &s.inner.inference_unavailable;
        issuer = &s.inner.issuer;
        lag_pairs = &s.inner.lag_pairs;
        matched = &s.inner.matched;
        policy = &s.inner.policy;
        post_close = &s.inner.post_close;
        scenario = &s.inner.scenario;
        scores = &s.inner.scores;
        slot = &s.inner.slot;
        target = &s.inner.target;
        tested_depth = &s.inner.tested_depth;
        unit = &s.inner.unit;
    }
);
plot_accessor!(
    PyForecastSummary,
    "ForecastSummary",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PyForecastSummary,
    "ForecastSummary",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "SignalHorizon")]
#[pyclass(name = "SignalHorizon", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PySignalHorizon {
    pub(super) inner: econ::SignalHorizon,
}

serde_repr!(PySignalHorizon, "SignalHorizon");
wire_methods!(
    PySignalHorizon,
    econ::SignalHorizon,
    "SignalHorizon",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PySignalHorizon("SignalHorizon", module = "finstack_quant.econ._results") | s | {
        horizon = &s.inner.horizon;
        outcomes = &s.inner.outcomes;
        premia = &s.inner.premia;
    }
);
py_getters!(PySignalHorizon("SignalHorizon", module = "finstack_quant.econ._results") |s| {
    study -> PySignalStudy = PySignalStudy {inner:s.inner.study.clone()};
});
plot_accessor!(
    PySignalHorizon,
    "SignalHorizon",
    module = "finstack_quant.econ._results"
);
#[doc = pydoc!("finstack_quant.econ._results", "EvaluateSignalsFit")]
#[pyclass(
    name = "EvaluateSignalsFit",
    module = "finstack_quant.econ",
    frozen,
    eq
)]
#[derive(PartialEq)]
pub(super) struct PyEvaluateSignalsFit {
    pub(super) inner: econ::EvaluateSignalsFit,
}

serde_repr!(PyEvaluateSignalsFit, "EvaluateSignalsFit");
wire_methods!(
    PyEvaluateSignalsFit,
    econ::EvaluateSignalsFit,
    "EvaluateSignalsFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyEvaluateSignalsFit(
        "EvaluateSignalsFit",
        module = "finstack_quant.econ._results"
    ) | s
        | {
            as_of = &s.inner.as_of;
            benchmark = &s.inner.benchmark;
            cash = &s.inner.cash;
            exclusions = &s.inner.exclusions;
        }
);
py_getters!(PyEvaluateSignalsFit("EvaluateSignalsFit", module = "finstack_quant.econ._results") |s| {
    horizons -> Vec<PySignalHorizon> = s.inner.horizons.iter().cloned().map(|inner|PySignalHorizon{inner}).collect();
});
plot_accessor!(
    PyEvaluateSignalsFit,
    "EvaluateSignalsFit",
    module = "finstack_quant.econ._results"
);
tabular_methods!(
    PyEvaluateSignalsFit,
    "EvaluateSignalsFit",
    module = "finstack_quant.econ._results",
    table = to_table
);

#[doc = pydoc!("finstack_quant.econ._results", "LogitFit")]
#[pyclass(name = "LogitFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyLogitFit {
    pub(super) inner: econ::LogitFit,
}

serde_repr!(PyLogitFit, "LogitFit");
wire_methods!(
    PyLogitFit,
    econ::LogitFit,
    "LogitFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyLogitFit("LogitFit", module = "finstack_quant.econ._results") | s | {
        coefficients = &s.inner.coefficients;
        intercept = &s.inner.intercept;
        iterations = &s.inner.iterations;
        log_likelihood = &s.inner.log_likelihood;
        n_obs = &s.inner.n_obs;
        names = &s.inner.names;
        probabilities = &s.inner.probabilities;
        ridge = &s.inner.ridge;
        std_errors = &s.inner.std_errors;
    }
);
plot_accessor!(
    PyLogitFit,
    "LogitFit",
    module = "finstack_quant.econ._results"
);
impl PyLogitFit {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}
tabular_methods!(
    PyLogitFit,
    "LogitFit",
    module = "finstack_quant.econ._results"
);

#[doc = pydoc!("finstack_quant.econ._results", "QuantileFit")]
#[pyclass(name = "QuantileFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyQuantileFit {
    pub(super) inner: econ::QuantileFit,
}

serde_repr!(PyQuantileFit, "QuantileFit");
wire_methods!(
    PyQuantileFit,
    econ::QuantileFit,
    "QuantileFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyQuantileFit("QuantileFit", module = "finstack_quant.econ._results") | s | {
        coefficients = &s.inner.coefficients;
        crossings = &s.inner.crossings;
        duality_gaps = &s.inner.duality_gaps;
        feasibility = &s.inner.feasibility;
        fitted = &s.inner.fitted;
        intercept = &s.inner.intercept;
        iterations = &s.inner.iterations;
        n_obs = &s.inner.n_obs;
        names = &s.inner.names;
        objectives = &s.inner.objectives;
        quantiles = &s.inner.quantiles;
        residuals = &s.inner.residuals;
        uncertainty = &s.inner.uncertainty;
    }
);
plot_accessor!(
    PyQuantileFit,
    "QuantileFit",
    module = "finstack_quant.econ._results"
);
impl PyQuantileFit {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}
tabular_methods!(
    PyQuantileFit,
    "QuantileFit",
    module = "finstack_quant.econ._results"
);

#[doc = pydoc!("finstack_quant.econ._results", "RobustFit")]
#[pyclass(name = "RobustFit", module = "finstack_quant.econ", frozen, eq)]
#[derive(PartialEq)]
pub(super) struct PyRobustFit {
    pub(super) inner: econ::RobustFit,
}

serde_repr!(PyRobustFit, "RobustFit");
wire_methods!(
    PyRobustFit,
    econ::RobustFit,
    "RobustFit",
    module = "finstack_quant.econ._results"
);
serde_getters!(
    PyRobustFit("RobustFit", module = "finstack_quant.econ._results") | s | {
        coefficients = &s.inner.coefficients;
        fitted = &s.inner.fitted;
        intercept = &s.inner.intercept;
        iterations = &s.inner.iterations;
        n_obs = &s.inner.n_obs;
        names = &s.inner.names;
        residuals = &s.inner.residuals;
        scale = &s.inner.scale;
        uncertainty = &s.inner.uncertainty;
        weights = &s.inner.weights;
    }
);
plot_accessor!(
    PyRobustFit,
    "RobustFit",
    module = "finstack_quant.econ._results"
);
impl PyRobustFit {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}
tabular_methods!(
    PyRobustFit,
    "RobustFit",
    module = "finstack_quant.econ._results"
);
