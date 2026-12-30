//! Host conversions and registration for the econometric estimators.

mod accounts;
mod credit;
mod custom;
mod diagnostics;
mod dynamics;
mod empirical;
mod estimators;
mod evaluation;
mod fundamentals;
mod latent;

mod time_series;

mod moments;

mod input;
mod markets;
mod models;
mod research;
mod results;
mod risk;
mod schema;
mod series;
mod shared;
mod spreads;
mod structural;
mod validation;

use pyo3::prelude::*;
use pyo3::types::PyList;

/// Register the econometric estimators and their schema registry.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "econ")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.econ", "__module__"),
    )?;
    m.add_function(wrap_pyfunction!(diagnostics::adf, &m)?)?;
    m.add_function(wrap_pyfunction!(validation::penalized_table, &m)?)?;
    m.add_function(wrap_pyfunction!(validation::encompassing_table, &m)?)?;
    m.add_function(wrap_pyfunction!(
        validation::model_confidence_set_table,
        &m
    )?)?;
    m.add_function(wrap_pyfunction!(fundamentals::mixed_effects_table, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::news_table, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::dynamic_factor_table, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::quantile_table, &m)?)?;
    m.add_function(wrap_pyfunction!(models::equilibrium_table, &m)?)?;
    m.add_function(wrap_pyfunction!(models::balance_table, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::dcc_scores_table, &m)?)?;
    m.add_function(wrap_pyfunction!(research::joint_metric_table, &m)?)?;
    m.add_function(wrap_pyfunction!(research::trial_std_dev, &m)?)?;
    m.add_function(wrap_pyfunction!(research::adjust_p_values, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::anderson_rubin, &m)?)?;
    m.add_function(wrap_pyfunction!(risk::arch_lm, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::ardl, &m)?)?;
    m.add_function(wrap_pyfunction!(models::arima, &m)?)?;
    m.add_function(wrap_pyfunction!(models::balance, &m)?)?;
    m.add_function(wrap_pyfunction!(models::bellman, &m)?)?;
    m.add_function(wrap_pyfunction!(research::chow_test, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::combine_forecasts, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::conditional_var, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::conditional_var_table, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::releases_as_of, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::splice_drivers, &m)?)?;
    m.add_function(wrap_pyfunction!(series::hp, &m)?)?;
    m.add_function(wrap_pyfunction!(series::spectrum, &m)?)?;
    m.add_function(wrap_pyfunction!(models::correlogram, &m)?)?;
    m.add_function(wrap_pyfunction!(research::cusum_test, &m)?)?;
    m.add_function(wrap_pyfunction!(models::decompose, &m)?)?;
    m.add_function(wrap_pyfunction!(research::deflated_sharpe, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::did, &m)?)?;
    m.add_function(wrap_pyfunction!(risk::distribution_fit, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::engle_granger, &m)?)?;
    m.add_function(wrap_pyfunction!(models::equilibrium, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::evaluate_events, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::event_reviews_table, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::evaluate_forecasts, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::explain_forecast, &m)?)?;
    m.add_function(wrap_pyfunction!(research::fama_macbeth, &m)?)?;
    m.add_function(wrap_pyfunction!(research::fama_macbeth_table, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::fixed_effects, &m)?)?;
    m.add_function(wrap_pyfunction!(research::forward_returns, &m)?)?;
    m.add_function(wrap_pyfunction!(risk::garch, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::gmm, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::half_life_interval, &m)?)?;
    m.add_function(wrap_pyfunction!(diagnostics::hurst, &m)?)?;
    m.add_function(wrap_pyfunction!(models::inverse_transform, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::iv, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::johansen, &m)?)?;
    m.add_function(wrap_pyfunction!(research::joint_metric_test, &m)?)?;
    m.add_function(wrap_pyfunction!(models::kalman, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::kpss, &m)?)?;
    m.add_function(wrap_pyfunction!(accounts::footprint, &m)?)?;
    m.add_function(wrap_pyfunction!(accounts::incidence, &m)?)?;
    m.add_function(wrap_pyfunction!(accounts::inspect_io, &m)?)?;
    m.add_function(wrap_pyfunction!(accounts::io_catalogue, &m)?)?;
    m.add_function(wrap_pyfunction!(accounts::network_equilibrium, &m)?)?;
    m.add_function(wrap_pyfunction!(accounts::read_io, &m)?)?;
    m.add_function(wrap_pyfunction!(accounts::regional, &m)?)?;
    m.add_function(wrap_pyfunction!(accounts::sparse_io, &m)?)?;
    m.add_function(wrap_pyfunction!(accounts::value_chain, &m)?)?;
    m.add_function(wrap_pyfunction!(models::leontief, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::linear, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::wild_cluster, &m)?)?;
    m.add_class::<shared::PyExhibitFit>()?;
    m.add_function(wrap_pyfunction!(shared::bounded_regression, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::citations, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::dataset, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::exhibit, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::expectation, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::generate_batch, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::generate_sample, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::matrix_diagnostics, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::prepare_sample, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::prepared_table, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::report, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::report_prediction_table, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::report_table, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::restore_sample, &m)?)?;
    m.add_function(wrap_pyfunction!(shared::study_archive, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::aggregate_law, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::cohorts, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::collocation, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::constrained_minimum, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::continuous_economy, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::counterfactual, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::dsge_var, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::dynamics, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::estimate_model, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::hank, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::household, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::household_choices, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::information, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::match_model, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::particle_filter, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::perturbation, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::realize, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::recoverability, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::recursive_utility, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::smc_squared, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::solve_policy, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::sovereign_default, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::steady_state, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::tempered_smc, &m)?)?;
    m.add_function(wrap_pyfunction!(structural::transition_path, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::arfima, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::bayesian_var, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::bekk, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::components, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::conditional_variance, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::factor_system, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::factor_var, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::garch_midas, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::generalized_factors, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::grouped_news, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::linear_states, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::markov_switching, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::memory_test, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::mixed_var, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::quantile_factors, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::riccati, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::sarima, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::seasonal_adjustment, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::seasonal_reconstruction, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::simulation_smoother, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::smooth_transition, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::static_factors, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::stochastic_volatility, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::threshold_test, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::tvp_var, &m)?)?;
    m.add_function(wrap_pyfunction!(latent::vintage_bridge, &m)?)?;

    m.add_function(wrap_pyfunction!(time_series::ar_spectrum, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::ardl_bounds, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::baxter_king, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::beveridge_nelson, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::boosted_hp, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::bubble_scan, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::burg_spectrum, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::calendar_sample, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::cointegrating_regression, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::correlated_components, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::filter_response, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::forecast_accuracy, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::fourier_filter, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::fundamentalness, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::hamilton, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::identify, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::long_run_covariance, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::midas, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::panel_causality, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::panel_cointegration, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::panel_roots, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::panel_var, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::periodogram_test, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::projections, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::quantile_var, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::residual_cointegration, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::separate, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::shock_tests, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::shocks, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::stability, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::structural_projection, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::summarize_shocks, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::svarma, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::svec, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::transfer, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::unit_root, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::var_analysis, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::variance_shifts, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::variance_tests, &m)?)?;
    m.add_function(wrap_pyfunction!(time_series::vecm_system, &m)?)?;

    m.add_function(wrap_pyfunction!(empirical::adoption, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::anderson_rubin_set, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::attention, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::attention_logit, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::autocovariances, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::bacon, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::binscatter, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::censored, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::choice, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::compare_groups, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::count_regression, &m)?)?;
    m.add_function(wrap_pyfunction!(custom::custom_covariance, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::density, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::density_jump, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::discontinuity, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::goodness_of_fit, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::heckman, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::k_class, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::local_smooth, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::model_search, &m)?)?;
    m.add_function(wrap_pyfunction!(moments::nonlinear_gmm, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::normality, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::panel_ardl, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::panel_choice, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::panel_errors, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::panel_iv, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::panel_test, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::penalty_path, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::quantile_inference, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::regression_diagnostic, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::resistant, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::sandwich, &m)?)?;
    m.add_function(wrap_pyfunction!(moments::smm, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::spline, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::static_panel, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::system_gmm, &m)?)?;
    m.add_function(wrap_pyfunction!(empirical::systems, &m)?)?;

    m.add_function(wrap_pyfunction!(estimators::logit, &m)?)?;
    m.add_function(wrap_pyfunction!(diagnostics::mean_reversion, &m)?)?;
    m.add_function(wrap_pyfunction!(diagnostics::metric_test, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::nowcast, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::nowcast_table, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::ou_fit, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::panel_dependence, &m)?)?;
    m.add_function(wrap_pyfunction!(models::pca, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::predict, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::predict_ardl, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::predict_logit, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::predict_quantile, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::predict_robust, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::simulate_ardl, &m)?)?;
    m.add_class::<evaluation::PyArdlSimulation>()?;
    m.add_class::<evaluation::PyArdlSimulationStep>()?;
    m.add_class::<evaluation::PyPredictiveDistribution>()?;
    m.add_class::<evaluation::PyResidualDependence>()?;
    m.add_function(wrap_pyfunction!(models::project_pca, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::quantile, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::rd, &m)?)?;
    m.add_function(wrap_pyfunction!(research::reality_check, &m)?)?;
    m.add_function(wrap_pyfunction!(models::reconstruct_pca, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::reversion_report, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::reversion_table, &m)?)?;
    m.add_function(wrap_pyfunction!(risk::risk_backtest, &m)?)?;
    m.add_function(wrap_pyfunction!(risk::risk_replay, &m)?)?;
    m.add_function(wrap_pyfunction!(estimators::robust, &m)?)?;
    m.add_function(wrap_pyfunction!(research::rolling_linear, &m)?)?;
    m.add_function(wrap_pyfunction!(evaluation::sample, &m)?)?;
    m.add_function(wrap_pyfunction!(models::select_lags, &m)?)?;
    m.add_function(wrap_pyfunction!(diagnostics::sharpe_test, &m)?)?;
    m.add_function(wrap_pyfunction!(research::signal_study, &m)?)?;
    m.add_function(wrap_pyfunction!(research::spa_test, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::pair_distances, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::least_predictable_basket, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::basket_spread, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::constrained_basket, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::partial_cointegration, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::vine_scores, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::mixed_vine, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::ou_passage, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::ou_thresholds, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::sparse_basket, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::pair_clusters, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::kernel_residuals, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::spread_scores, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::rolling_spread_scores, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::band_positions, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::spread_study, &m)?)?;
    m.add_function(wrap_pyfunction!(models::transform, &m)?)?;
    m.add_function(wrap_pyfunction!(models::var, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::variance_ratio, &m)?)?;
    m.add_function(wrap_pyfunction!(spreads::variance_ratio_table, &m)?)?;
    m.add_function(wrap_pyfunction!(risk::volatility_forecast, &m)?)?;
    m.add_function(wrap_pyfunction!(research::wald_test, &m)?)?;
    m.add_function(wrap_pyfunction!(validation::encompassing, &m)?)?;
    m.add_function(wrap_pyfunction!(validation::folds, &m)?)?;
    m.add_function(wrap_pyfunction!(validation::model_confidence_set, &m)?)?;
    m.add_function(wrap_pyfunction!(validation::penalized, &m)?)?;
    m.add_function(wrap_pyfunction!(validation::predict_penalized, &m)?)?;
    m.add_function(wrap_pyfunction!(validation::recalibrate, &m)?)?;
    m.add_function(wrap_pyfunction!(markets::evaluate_signals, &m)?)?;
    m.add_function(wrap_pyfunction!(markets::event_study, &m)?)?;
    m.add_function(wrap_pyfunction!(markets::event_study_table, &m)?)?;
    m.add_function(wrap_pyfunction!(markets::predictive, &m)?)?;
    m.add_function(wrap_pyfunction!(markets::predictive_table, &m)?)?;
    m.add_function(wrap_pyfunction!(fundamentals::breaks, &m)?)?;
    m.add_function(wrap_pyfunction!(fundamentals::dynamic_panel, &m)?)?;
    m.add_function(wrap_pyfunction!(fundamentals::mixed_effects, &m)?)?;
    m.add_function(wrap_pyfunction!(fundamentals::nardl, &m)?)?;
    m.add_function(wrap_pyfunction!(fundamentals::predict_mixed, &m)?)?;
    m.add_function(wrap_pyfunction!(credit::competing_risks, &m)?)?;
    m.add_function(wrap_pyfunction!(credit::evaluate_migration, &m)?)?;
    m.add_function(wrap_pyfunction!(credit::evaluate_survival, &m)?)?;
    m.add_function(wrap_pyfunction!(credit::facility_path, &m)?)?;
    m.add_function(wrap_pyfunction!(credit::migration, &m)?)?;
    m.add_function(wrap_pyfunction!(credit::predict_migration, &m)?)?;
    m.add_function(wrap_pyfunction!(credit::predict_survival, &m)?)?;
    m.add_function(wrap_pyfunction!(credit::survival, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::bvar, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::dcc, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::dynamic_factor, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::dynamic_regression, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::ecm, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::factor_nowcast, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::local_projection, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::news, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::panel_projection, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::regime, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::threshold, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::vecm, &m)?)?;
    m.add_function(wrap_pyfunction!(dynamics::vecm_table, &m)?)?;
    m.add_class::<results::PyLinearFit>()?;
    m.add_class::<results::PyIvFit>()?;
    m.add_class::<results::PyFeFit>()?;
    m.add_class::<results::PyRollingFit>()?;
    m.add_class::<results::PyCorrelogramFit>()?;
    m.add_class::<results::PyDidFit>()?;
    m.add_class::<results::PyGarchFit>()?;
    m.add_class::<results::PyRegimeFit>()?;
    m.add_class::<results::PyPcaFit>()?;
    m.add_class::<results::PyKalmanFit>()?;
    m.add_class::<results::PyArimaFit>()?;
    m.add_class::<results::PyVarFit>()?;
    m.add_class::<results::PyForecastEvaluation>()?;
    m.add_class::<results::PyForecastExplanation>()?;
    m.add_class::<results::PyDecompositionFit>()?;
    m.add_class::<results::PySignalStudy>()?;
    m.add_class::<results::PySpreadStudy>()?;
    m.add_class::<results::PyRiskReplay>()?;
    m.add_class::<results::PyForecastSummary>()?;
    m.add_class::<results::PySignalHorizon>()?;
    m.add_class::<results::PyEvaluateSignalsFit>()?;
    schema::register(py, &m)?;
    let all = PyList::new(
        py,
        [
            "adf",
            "adjust_p_values",
            "anderson_rubin",
            "arch_lm",
            "ardl",
            "arima",
            "balance",
            "bellman",
            "breaks",
            "bvar",
            "chow_test",
            "combine_forecasts",
            "competing_risks",
            "conditional_var",
            "conditional_var_table",
            "correlogram",
            "hp",
            "spectrum",
            "cusum_test",
            "dcc",
            "decompose",
            "deflated_sharpe",
            "did",
            "distribution_fit",
            "dynamic_factor",
            "dynamic_panel",
            "dynamic_regression",
            "ecm",
            "encompassing",
            "engle_granger",
            "equilibrium",
            "evaluate_events",
            "event_reviews_table",
            "evaluate_forecasts",
            "evaluate_migration",
            "evaluate_signals",
            "evaluate_survival",
            "event_study",
            "event_study_table",
            "explain_forecast",
            "facility_path",
            "factor_nowcast",
            "fama_macbeth",
            "fama_macbeth_table",
            "fixed_effects",
            "folds",
            "forward_returns",
            "garch",
            "gmm",
            "half_life_interval",
            "hurst",
            "inverse_transform",
            "iv",
            "johansen",
            "joint_metric_test",
            "kalman",
            "kpss",
            "footprint",
            "incidence",
            "inspect_io",
            "io_catalogue",
            "network_equilibrium",
            "read_io",
            "regional",
            "sparse_io",
            "value_chain",
            "leontief",
            "linear",
            "local_projection",
            "logit",
            "mean_reversion",
            "metric_test",
            "migration",
            "mixed_effects",
            "model_confidence_set",
            "nardl",
            "news",
            "nowcast",
            "nowcast_table",
            "ou_fit",
            "panel_dependence",
            "panel_projection",
            "pca",
            "penalized",
            "predict",
            "predict_ardl",
            "predict_logit",
            "predict_migration",
            "predict_mixed",
            "predict_penalized",
            "predict_quantile",
            "predict_robust",
            "predict_survival",
            "predictive",
            "predictive_table",
            "project_pca",
            "quantile",
            "rd",
            "reality_check",
            "recalibrate",
            "reconstruct_pca",
            "regime",
            "releases_as_of",
            "reversion_report",
            "reversion_table",
            "risk_backtest",
            "risk_replay",
            "robust",
            "rolling_linear",
            "sample",
            "schema",
            "select_lags",
            "sharpe_test",
            "signal_study",
            "simulate_ardl",
            "LinearFit",
            "IvFit",
            "FeFit",
            "RollingFit",
            "CorrelogramFit",
            "DidFit",
            "GarchFit",
            "RegimeFit",
            "PcaFit",
            "KalmanFit",
            "ArimaFit",
            "VarFit",
            "ForecastEvaluation",
            "ForecastExplanation",
            "DecompositionFit",
            "SignalStudy",
            "SpreadStudy",
            "RiskReplay",
            "ForecastSummary",
            "SignalHorizon",
            "EvaluateSignalsFit",
            "ArdlSimulation",
            "ArdlSimulationStep",
            "PredictiveDistribution",
            "ResidualDependence",
            "spa_test",
            "splice_drivers",
            "pair_distances",
            "least_predictable_basket",
            "basket_spread",
            "constrained_basket",
            "partial_cointegration",
            "vine_scores",
            "mixed_vine",
            "ou_passage",
            "ou_thresholds",
            "sparse_basket",
            "pair_clusters",
            "kernel_residuals",
            "spread_scores",
            "rolling_spread_scores",
            "band_positions",
            "spread_study",
            "survival",
            "threshold",
            "transform",
            "var",
            "variance_ratio",
            "variance_ratio_table",
            "vecm",
            "vecm_table",
            "volatility_forecast",
            "wald_test",
            "wild_cluster",
            "ExhibitFit",
            "bounded_regression",
            "citations",
            "dataset",
            "exhibit",
            "expectation",
            "generate_batch",
            "generate_sample",
            "matrix_diagnostics",
            "prepare_sample",
            "prepared_table",
            "report",
            "report_prediction_table",
            "report_table",
            "restore_sample",
            "study_archive",
            "aggregate_law",
            "cohorts",
            "collocation",
            "constrained_minimum",
            "continuous_economy",
            "counterfactual",
            "dsge_var",
            "dynamics",
            "estimate_model",
            "hank",
            "household",
            "household_choices",
            "information",
            "match_model",
            "particle_filter",
            "perturbation",
            "realize",
            "recoverability",
            "recursive_utility",
            "smc_squared",
            "solve_policy",
            "sovereign_default",
            "steady_state",
            "tempered_smc",
            "transition_path",
            "arfima",
            "bayesian_var",
            "bekk",
            "components",
            "conditional_variance",
            "factor_system",
            "factor_var",
            "garch_midas",
            "generalized_factors",
            "grouped_news",
            "linear_states",
            "markov_switching",
            "memory_test",
            "mixed_var",
            "quantile_factors",
            "riccati",
            "sarima",
            "seasonal_adjustment",
            "seasonal_reconstruction",
            "simulation_smoother",
            "smooth_transition",
            "static_factors",
            "stochastic_volatility",
            "threshold_test",
            "tvp_var",
            "vintage_bridge",
            "ar_spectrum",
            "ardl_bounds",
            "baxter_king",
            "beveridge_nelson",
            "boosted_hp",
            "bubble_scan",
            "burg_spectrum",
            "calendar_sample",
            "cointegrating_regression",
            "correlated_components",
            "filter_response",
            "forecast_accuracy",
            "fourier_filter",
            "fundamentalness",
            "hamilton",
            "identify",
            "long_run_covariance",
            "midas",
            "panel_causality",
            "panel_cointegration",
            "panel_roots",
            "panel_var",
            "periodogram_test",
            "projections",
            "quantile_var",
            "residual_cointegration",
            "separate",
            "shock_tests",
            "shocks",
            "stability",
            "structural_projection",
            "summarize_shocks",
            "svarma",
            "svec",
            "transfer",
            "unit_root",
            "var_analysis",
            "variance_shifts",
            "variance_tests",
            "vecm_system",
            "adoption",
            "anderson_rubin_set",
            "attention",
            "attention_logit",
            "autocovariances",
            "bacon",
            "binscatter",
            "censored",
            "choice",
            "compare_groups",
            "count_regression",
            "custom_covariance",
            "density",
            "density_jump",
            "discontinuity",
            "goodness_of_fit",
            "heckman",
            "k_class",
            "local_smooth",
            "model_search",
            "nonlinear_gmm",
            "normality",
            "panel_ardl",
            "panel_choice",
            "panel_errors",
            "panel_iv",
            "panel_test",
            "penalty_path",
            "quantile_inference",
            "regression_diagnostic",
            "resistant",
            "sandwich",
            "smm",
            "spline",
            "static_panel",
            "system_gmm",
            "systems",
            "penalized_table",
            "encompassing_table",
            "model_confidence_set_table",
            "mixed_effects_table",
            "news_table",
            "dynamic_factor_table",
            "quantile_table",
            "equilibrium_table",
            "balance_table",
            "dcc_scores_table",
            "joint_metric_table",
            "trial_std_dev",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)
}
