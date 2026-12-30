//! Time-series estimation and forecast comparison schemas. Each example pairs a
//! method-specific request with output produced by the corresponding estimator or test.

use super::registry::econ_schema;
use crate::{
    AccuracyFit, AccuracySpec, ArSpectrumFit, ArSpectrumSpec, ArdlBoundsFit, ArdlBoundsSpec,
    BaxterKingFit, BaxterKingSpec, BeveridgeNelsonFit, BeveridgeNelsonSpec, BoostedHpFit,
    BoostedHpSpec, BubbleFit, BubbleSpec, BurgSpectrumFit, BurgSpectrumSpec, CalendarFit,
    CalendarSpec, CointegratingFit, CointegratingSpec, CorrelatedComponentsFit,
    CorrelatedComponentsSpec, FilterResponseFit, FilterResponseSpec, FourierFilterFit,
    FourierFilterSpec, FundamentalnessFit, FundamentalnessSpec, HamiltonFit, HamiltonSpec,
    IdentificationFit, IdentificationSpec, LongRunFit, LongRunSpec, MidasFit, MidasSpec,
    PanelCausalityFit, PanelCausalitySpec, PanelCointFit, PanelCointSpec, PanelRootFit,
    PanelRootSpec, PanelVarFit, PanelVarSpec, PeriodogramTestFit, PeriodogramTestSpec,
    ProjectionStudyFit, ProjectionStudySpec, QuantileVarFit, QuantileVarSpec, ResidualCointFit,
    ResidualCointSpec, RootFit, RootSpec, SeparationFit, SeparationSpec, ShockFit, ShockSpec,
    ShockSummaryFit, ShockSummarySpec, ShockTestsFit, ShockTestsSpec, StabilityFit, StabilitySpec,
    StructuralProjectionFit, StructuralProjectionSpec, SvarmaFit, SvarmaSpec, SvecFit, SvecSpec,
    TransferFit, TransferSpec, VarAnalysisFit, VarAnalysisSpec, VarianceShiftFit,
    VarianceShiftSpec, VarianceTestsFit, VarianceTestsSpec, VecmSystemFit, VecmSystemSpec,
};
use finstack_quant_core::schema::SchemaArtifact;
pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        AccuracyFit,
        "accuracy_fit",
        Output,
        "Evaluation audit and group-order MAPE and sMAPE in percent, MASE, Theil U1 and U2 relative to unchanged issue-time base, error fractions and one-sided adjusted tests. Undefined ratios and unsupported tests are absent.",
        crate::forecast_accuracy(&super::accuracy::forecast_accuracy())?
    ),
    econ_schema!(
        AccuracySpec,
        "accuracy_spec",
        Input,
        "Compare point forecasts on matched vintages with seasonal scaling and nested tests.",
        super::accuracy::forecast_accuracy()
    ),
    econ_schema!(
        ArSpectrumFit,
        "ar_spectrum_fit",
        Output,
        "Estimated autoregressive coefficients in lag order, optional constant, conditional maximum likelihood innovation variance, number of fitted rows and the transfer response including two-sided spectral density per cycle per observation. The constant affects the level only.",
        crate::ar_spectrum(&super::frequency::ar_spectrum())?
    ),
    econ_schema!(
        ArSpectrumSpec,
        "ar_spectrum_spec",
        Input,
        "Estimate the stationary spectrum of an autoregression by conditional least squares.",
        super::frequency::ar_spectrum()
    ),
    econ_schema!(
        ArdlBoundsFit,
        "ardl_bounds_fit",
        Output,
        "Selected order, common-sample scores, error correction terms, level coefficients and aligned predictions, long-run slopes, standard errors, step multipliers, symmetry and bounds decisions. A restricted constant or trend precludes t bounds. An unresolved adjustment fails the fit.",
        crate::ardl_bounds(&super::distributed::ardl_bounds())?
    ),
    econ_schema!(
        ArdlBoundsSpec,
        "ardl_bounds_spec",
        Input,
        "Select a linear or asymmetric ARDL and test for a conditional levels relationship.",
        super::distributed::ardl_bounds()
    ),
    econ_schema!(
        BaxterKingFit,
        "baxter_king_fit",
        Output,
        "Zero-sum weights ordered from earliest to latest, interior periods, cycle and remaining trend in level units, and endpoint losses. This is a two-sided historical decomposition.",
        crate::baxter_king(&super::filters::baxter_king())?
    ),
    econ_schema!(
        BaxterKingSpec,
        "baxter_king_spec",
        Input,
        "Extract a symmetric Baxter–King band-pass cycle.",
        super::filters::baxter_king()
    ),
    econ_schema!(
        BeveridgeNelsonFit,
        "beveridge_nelson_fit",
        Output,
        "Long-horizon trend and transitory cycle in level units from the first scored innovation, periods, leading loss, drift per period, ARIMA estimates and long-run innovation loading. Each projection uses the filtered growth state through that date.",
        crate::beveridge_nelson(&super::filters::beveridge_nelson())?
    ),
    econ_schema!(
        BeveridgeNelsonSpec,
        "beveridge_nelson_spec",
        Input,
        "Compute a Beveridge–Nelson trend from an ARIMA growth model.",
        super::filters::beveridge_nelson()
    ),
    econ_schema!(
        BoostedHpFit,
        "boosted_hp_fit",
        Output,
        "Chosen two-sided HP decomposition, selection rule and scores by pass. BIC searches the entire grid, preferring earlier ties. ADF stops at the first MacKinnon p-value below alpha, or retains the final pass if none qualifies. These probabilities are stopping diagnostics.",
        crate::boosted_hp(&super::filters::boosted_hp())?
    ),
    econ_schema!(
        BoostedHpSpec,
        "boosted_hp_spec",
        Input,
        "Select a boosted HP pass count by modified BIC or a residual ADF rule.",
        super::filters::boosted_hp()
    ),
    econ_schema!(
        BubbleFit,
        "bubble_fit",
        Output,
        "Right-tail unit-root tests with simulated critical values and inclusive add-one p-values, the dated expanding and backward-supremum paths and pointwise critical sequences. Episodes are inclusive intervals on each path meeting duration, without conditioning on the global decision. Singular windows and excessive scans fail the request.",
        crate::bubble_scan(&super::bubbles::bubble_scan())?
    ),
    econ_schema!(
        BubbleSpec,
        "bubble_spec",
        Input,
        "Test for explosive episodes with fixed-start SADF and moving-start GSADF and date sustained exceedances.",
        super::bubbles::bubble_scan()
    ),
    econ_schema!(
        BurgSpectrumFit,
        "burg_spectrum_fit",
        Output,
        "Selected lag order, autoregressive coefficients, innovation variance, AIC differences and the innovation response with two-sided spectral density per cycle per observation.",
        crate::burg_spectrum(&super::frequency::burg_spectrum())?
    ),
    econ_schema!(
        BurgSpectrumSpec,
        "burg_spectrum_spec",
        Input,
        "Estimate a stationary autoregressive spectrum by Burg recursion with optional AIC order selection.",
        super::frequency::burg_spectrum()
    ),
    econ_schema!(
        CalendarFit,
        "calendar_fit",
        Output,
        "Selected rows, input positions and cell masks with original units plus separate counts for endpoints, interior gaps, missing values and retained cells per shift and column.",
        crate::calendar_sample(&super::calendar::calendar_sample())?
    ),
    econ_schema!(
        CalendarSpec,
        "calendar_spec",
        Input,
        "Freeze fiscal vintages and separate edge losses from gaps on each entity calendar.",
        super::calendar::calendar_sample()
    ),
    econ_schema!(
        CointegratingFit,
        "cointegrating_fit",
        Output,
        "Original-row indices, deterministic coefficients, slopes in input order, structural residuals in y units, long-run covariance corrections and slope covariance. The DOLS sample drops boundary rows without every requested change.",
        crate::cointegrating_regression(&super::coint::cointegrating_regression())?
    ),
    econ_schema!(
        CointegratingSpec,
        "cointegrating_spec",
        Input,
        "Estimate a long-run relationship among integrated series with FMOLS, CCR or DOLS.",
        super::coint::cointegrating_regression()
    ),
    econ_schema!(
        CorrelatedComponentsFit,
        "correlated_components_fit",
        Output,
        "Filtered and full-sample smoothed trend and cycle in level units for every period, with Gaussian log likelihood conditional on the supplied prior and parameters. Observations are the exact sum of the two states.",
        crate::correlated_components(&super::filters::correlated_components())?
    ),
    econ_schema!(
        CorrelatedComponentsSpec,
        "correlated_components_spec",
        Input,
        "Filter and smooth correlated permanent and transitory components of a level series.",
        super::filters::correlated_components()
    ),
    econ_schema!(
        FilterResponseFit,
        "filter_response_fit",
        Output,
        "Signed real and imaginary weights, absolute gain and phase in radians for each frequency. Phase is unavailable at transfer zeros. Symmetric negative responses carry phase pi.",
        crate::filter_response(&super::frequency::filter_response())?
    ),
    econ_schema!(
        FilterResponseSpec,
        "filter_response_spec",
        Input,
        "Evaluate idealized trend and cycle filter responses.",
        super::frequency::filter_response()
    ),
    econ_schema!(
        FourierFilterFit,
        "fourier_filter_fit",
        Output,
        "Filtered component and remainder in original units and input order, plus the retained nonnegative frequency bins and their frequencies. A zero lower cutoff retains the sample mean.",
        crate::fourier_filter(&super::frequency::fourier_filter())?
    ),
    econ_schema!(
        FourierFilterSpec,
        "fourier_filter_spec",
        Input,
        "Reconstruct a historical band of a regularly sampled series by Fourier projection.",
        super::frequency::fourier_filter()
    ),
    econ_schema!(
        FundamentalnessFit,
        "fundamentalness_fit",
        Output,
        "Upper-tail asymptotic normal p-value and centered spectral statistic for fundamentalness under independent non-Gaussian shocks. When factors are present, also returns one joint F test of all lagged factor coefficients per innovation, in column order. Rejection indicates remaining predictability.",
        crate::fundamentalness(&super::svarma::fundamentalness())?
    ),
    econ_schema!(
        FundamentalnessSpec,
        "fundamentalness_spec",
        Input,
        "Test Wold innovation predictability and information sufficiency.",
        super::svarma::fundamentalness()
    ),
    econ_schema!(
        HamiltonFit,
        "hamilton_fit",
        Output,
        "Fitted trend and residual cycle in level units at retained target periods, leading count lost_start, and coefficients in intercept then newest-first lag order. The full-sample coefficients use future data.",
        crate::hamilton(&super::filters::hamilton())?
    ),
    econ_schema!(
        HamiltonSpec,
        "hamilton_spec",
        Input,
        "Separate a historical trend from Hamilton regression errors.",
        super::filters::hamilton()
    ),
    econ_schema!(
        IdentificationFit,
        "identification_fit",
        Output,
        "Selected row-major impact factor, admissible factors and orthogonal rotations, unit shock scales, response envelopes from zero through H in horizon, response, shock order, restriction rejection counts, structural system coefficients, maximum share or proxy relevance and confidence sets where applicable. Sampled envelopes describe the retained draws only. Only the target column is identified by a single proxy or maximum-share criterion.",
        crate::identify(&super::identification::identify())?
    ),
    econ_schema!(
        IdentificationSpec,
        "identification_spec",
        Input,
        "Identify structural shocks and admissible impulse responses from a reduced-form VAR.",
        super::identification::identify()
    ),
    econ_schema!(
        LongRunFit,
        "long_run_fit",
        Output,
        "The symmetric covariance matrix in name order, effective row count and applied divisor, optional equation-by-lag coefficient matrix and companion radius. Prewhitening drops one leading row and restores the long-run response after weighting the residuals. Gaps otherwise use exact calendar offsets. No positive semidefinite projection is applied.",
        crate::long_run_covariance(&super::frequency::long_run_covariance())?
    ),
    econ_schema!(
        LongRunSpec,
        "long_run_spec",
        Input,
        "Estimate a multivariate long-run covariance with optional first-order VAR prewhitening.",
        super::frequency::long_run_covariance()
    ),
    econ_schema!(
        MidasFit,
        "midas_fit",
        Output,
        "Estimated intercept, autoregressive coefficients, driver lag coefficients from newest to oldest, shape parameters, selected release days, residuals and recursive conditional forecasts in original outcome units. Unsupported lags, rank failures and gaps in the visible calendar fail the fit. Pointwise normal prediction intervals include linearized parameter and independent innovation uncertainty.",
        crate::midas(&super::distributed::midas())?
    ),
    econ_schema!(
        MidasSpec,
        "midas_spec",
        Input,
        "Estimate mixed-frequency distributed lags and recursive forecasts at one dated information cutoff.",
        super::distributed::midas()
    ),
    econ_schema!(
        PanelCausalityFit,
        "panel_causality_fit",
        Output,
        "Issuer-specific Wald statistics in increasing ID order, their mean, the finite-time standardized statistic and two-sided normal probability. The large-time statistic is available for balanced samples.",
        crate::panel_causality(&super::panel_var::panel_causality())?
    ),
    econ_schema!(
        PanelCausalitySpec,
        "panel_causality_spec",
        Input,
        "Test heterogeneous Granger non-causality with Dumitrescu–Hurlin statistics.",
        super::panel_var::panel_causality()
    ),
    econ_schema!(
        PanelCointFit,
        "panel_coint_fit",
        Output,
        "Long-run slopes or named test statistics, individual contributions in input order, rejection tails, bootstrap settings and available probabilities. Panel bootstrap samples common time blocks. Fisher combines unit probabilities under cross-unit independence.",
        crate::panel_cointegration(&super::coint::panel_cointegration())?
    ),
    econ_schema!(
        PanelCointSpec,
        "panel_coint_spec",
        Input,
        "Estimate panel long-run slopes or test for panel cointegration on a common time axis.",
        super::coint::panel_cointegration()
    ),
    econ_schema!(
        PanelRootFit,
        "panel_root_fit",
        Output,
        "Raw statistic and its components, effective dates, test direction, null, simulation calibration and upper or lower tail probability with a finite simulation floor. Hadri tests stationarity. PANIC tests idiosyncratic unit roots and reports separate factor diagnostics.",
        crate::panel_roots(&super::panel_roots::panel_roots())?
    ),
    econ_schema!(
        PanelRootSpec,
        "panel_root_spec",
        Input,
        "Test unit roots or stationarity across a balanced panel with finite-sample simulation.",
        super::panel_roots::panel_roots()
    ),
    econ_schema!(
        PanelVarFit,
        "panel_var_fit",
        Output,
        "Selected zero-based candidate index, scores, equation fits, instrument matrix, stability and Wald tests, Cholesky responses through the requested horizon and variance shares by step, response and shock. Bootstrap draws refit the selected model using complete issuers. Singular resamples fail the request.",
        crate::panel_var(&super::panel_var::panel_var())?
    ),
    econ_schema!(
        PanelVarSpec,
        "panel_var_spec",
        Input,
        "Estimate a panel vector autoregression using equation-wise dynamic GMM.",
        super::panel_var::panel_var()
    ),
    econ_schema!(
        PeriodogramTestFit,
        "periodogram_test_fit",
        Output,
        "Interior frequencies in cycles per observation, normalized cumulative power, first peak, Fisher g and its finite-sample upper tail. Includes both the cumulative deviation from the uniform frequency grid and the two-sided uniform empirical CDF distance, each with its own asymptotic bridge probability.",
        crate::periodogram_test(&super::frequency::periodogram_test())?
    ),
    econ_schema!(
        PeriodogramTestSpec,
        "periodogram_test_spec",
        Input,
        "Test a dominant periodic component and cumulative spectral departures from Gaussian white noise.",
        super::frequency::periodogram_test()
    ),
    econ_schema!(
        ProjectionStudyFit,
        "projection_study_fit",
        Output,
        "Effects per shock unit or treatment contrasts, labels, original retained rows, uncertainty, joint covariance across supported responses, grid-based Anderson–Rubin sets for IV, and reasons for unavailable horizons. Intervals use normal critical values and condition on the supplied identification assumptions.",
        crate::projections(&super::projections::projections())?
    ),
    econ_schema!(
        ProjectionStudySpec,
        "projection_study_spec",
        Input,
        "Estimate dated local projections with horizon-specific support and joint inference.",
        super::projections::projections()
    ),
    econ_schema!(
        QuantileVarFit,
        "quantile_var_fit",
        Output,
        "Equation-wise quantile regressions, crossing diagnostics and one path per quantile. Forecasts are recursive plug-in paths in outcome units. Responses are indexed by horizon from zero, response and one-unit structural shock in supplied order.",
        crate::quantile_var(&super::panel_var::quantile_var())?
    ),
    econ_schema!(
        QuantileVarSpec,
        "quantile_var_spec",
        Input,
        "Fit recursive conditional quantile systems and trace structural unit shocks.",
        super::panel_var::quantile_var()
    ),
    econ_schema!(
        ResidualCointFit,
        "residual_coint_fit",
        Output,
        "Named statistics, rejection tails, fitted levels slopes and residuals, candidate break profiles and selected rows. Probabilities use the supplied bootstrap or a supported reference law and are absent for uncalibrated statistics. Hansen and Park test stability under cointegration.",
        crate::residual_cointegration(&super::coint::residual_cointegration())?
    ),
    econ_schema!(
        ResidualCointSpec,
        "residual_coint_spec",
        Input,
        "Test a levels relationship using residuals, an unknown regime shift or parameter stability.",
        super::coint::residual_cointegration()
    ),
    econ_schema!(
        RootFit,
        "root_fit",
        Output,
        "Null, effective period range, deterministic and lag settings and common-window scores relative to the minimum, selected frequencies and break dates, ordered statistics with rejection tails, simulated critical values, plus-one probabilities and separate decisions. Fourier methods also report the joint F statistic for excluding the selected sine and cosine. Simulations replay all searches with independent Gaussian innovations under a stationary, random-walk or seasonal random-walk null. Probabilities have resolution one over simulations plus one and are marginal for multiple statistics.",
        crate::unit_root(&super::roots::unit_root())?
    ),
    econ_schema!(
        RootSpec,
        "root_spec",
        Input,
        "Test level or trend stationarity, ordinary and seasonal unit roots, or roots with unknown breaks using reproducible finite-sample simulation.",
        super::roots::unit_root()
    ),
    econ_schema!(
        SeparationFit,
        "separation_fit",
        Output,
        "Impact matrix by variable and shock, centered structural shocks by date and component, whitening and unmixing matrices, criterion, method-specific inference and diagnostics for each start. Signs and permutations are conventional. Reject singular innovations and fits without a converged start.",
        crate::separate(&super::separation::separate())?
    ),
    econ_schema!(
        SeparationSpec,
        "separation_spec",
        Input,
        "Estimate an independent-shock decomposition of fitted VAR innovations.",
        super::separation::separate()
    ),
    econ_schema!(
        ShockFit,
        "shock_fit",
        Output,
        "Flat horizon by response by shock arrays from impact through H for impulse responses and one through H for variance shares. FEVD always uses standard-deviation shocks before response scaling or accumulation. Raw and row-normalized generalized shares are separate. Frequency results split H-step errors by band. History gives date-major initial, deterministic and shock components in original units. Pointwise inference reidentifies refits and cumulates within each draw.",
        crate::shocks(&super::shocks::shocks())?
    ),
    econ_schema!(
        ShockSpec,
        "shock_spec",
        Input,
        "Compute structural and generalized VAR impulse responses, variance shares and historical contributions.",
        super::shocks::shocks()
    ),
    econ_schema!(
        ShockSummaryFit,
        "shock_summary_fit",
        Output,
        "Coordinatewise posterior mean bounds across admissible selections, Fry–Pagan standardized median target, Inoue–Kilian highest-density joint mode and envelope of the highest-density mass. All summary paths use the input coordinate order. Conditional on supplied posterior draws and their structural density measure.",
        crate::summarize_shocks(&super::identification::summarize_shocks())?
    ),
    econ_schema!(
        ShockSummarySpec,
        "shock_summary_spec",
        Input,
        "Summarize equally weighted posterior rotations and robust posterior mean bounds.",
        super::identification::summarize_shocks()
    ),
    econ_schema!(
        ShockTestsFit,
        "shock_tests_fit",
        Output,
        "Joint permutation tests for distance covariance, Gaussian-kernel independence and empirical distribution discrepancies, pairwise statistics, marginal Jarque–Bera tests and number of Gaussian nulls retained by Holm correction. Diagnostics condition on the supplied shocks without refitting the identification step.",
        crate::shock_tests(&super::separation::shock_tests())?
    ),
    econ_schema!(
        ShockTestsSpec,
        "shock_tests_spec",
        Input,
        "Test structural shock independence and screen marginal Gaussianity.",
        super::separation::shock_tests()
    ),
    econ_schema!(
        StabilityFit,
        "stability_fit",
        Output,
        "First periods of new regimes, BIC path, recursive CUSUM and squared paths, upper-tail Andrews and score scans, optional fixed-date Chow, and conservative projected date sets conditional on a fixed break count. Simulated probabilities assume independent Gaussian errors of common variance and fixed regressors. Factor estimates use the entire vintage and suppress historical alarms.",
        crate::stability(&super::stability::stability())?
    ),
    econ_schema!(
        StabilitySpec,
        "stability_spec",
        Input,
        "Test regression stability and date multiple shifts with finite-sample conditional confidence sets.",
        super::stability::stability()
    ),
    econ_schema!(
        StructuralProjectionFit,
        "structural_projection_fit",
        Output,
        "Horizon-major impulse matrices in response by shock order with conditional HAC uncertainty, direct forecasts in original units, historical contributions and unexplained remainder, and raw and delete-one bias-corrected forecast error variance shares. Unsupported horizons carry reasons. The correction is unconstrained.",
        crate::structural_projection(&super::projections::structural_projection())?
    ),
    econ_schema!(
        StructuralProjectionSpec,
        "structural_projection_spec",
        Input,
        "Fit a multi-shock local projection system and decompose forecasts and history.",
        super::projections::structural_projection()
    ),
    econ_schema!(
        SvarmaFit,
        "svarma_fit",
        Output,
        "Regimes enumerate ordered real Schur blocks, preserving conjugate pairs. Each contains AR and MA matrices, impact, innovation covariance and autocovariances of the AR-filtered observations, two-sided shocks after trimming, root moduli and boundary-adjusted log likelihood. Selected is the zero-based minimum objective index. Gaussian data cannot generally identify the regime. Shocks have zero initial stable and terminal explosive states. Likelihood uses the large-sample Jacobian.",
        crate::svarma(&super::svarma::svarma())?
    ),
    econ_schema!(
        SvarmaSpec,
        "svarma_spec",
        Input,
        "Compare strong structural VARMA representations across reciprocal moving-average roots.",
        super::svarma::svarma()
    ),
    econ_schema!(
        SvecFit,
        "svec_fit",
        Output,
        "The fitted system, permanent shock count, impact and long-run effects by response and shock, history with recovered shocks, initial conditions, deterministic terms, contributions by shock and reconstructed levels on row-major dates starting at zero after the lag window, level responses at horizons zero through H and variance shares at horizons one through H by response and shock. Custom identification reports one admissible seeded rotation and rejects conflicting restrictions.",
        crate::svec(&super::equilibrium::svec())?
    ),
    econ_schema!(
        SvecSpec,
        "svec_spec",
        Input,
        "Identify permanent and transitory innovations from a fitted cointegrated system.",
        super::equilibrium::svec()
    ),
    econ_schema!(
        TransferFit,
        "transfer_fit",
        Output,
        "The requested frequencies, real and imaginary response, gain, phase in radians and two-sided density per cycle per observation. Phase is null at response zeros. The companion radius measures stability.",
        crate::transfer(&super::frequency::transfer())?
    ),
    econ_schema!(
        TransferSpec,
        "transfer_spec",
        Input,
        "Evaluate a stable linear filter and its output spectrum under white noise.",
        super::frequency::transfer()
    ),
    econ_schema!(
        VarAnalysisFit,
        "var_analysis_fit",
        Output,
        "OLS fit and common-window lag scores, Gaussian likelihood, corrected innovation covariance, companion roots, residual diagnostics and requested paths. Bootstrap uses centered joint innovations and bias-corrected refits. Conditions use fixed fitted coefficients and Gaussian shocks. Paths follow step then series order and report accepted simulations. Infeasible targets and exhausted simulation budgets raise errors.",
        crate::var_analysis(&super::reduced::var_analysis())?
    ),
    econ_schema!(
        VarAnalysisSpec,
        "var_analysis_spec",
        Input,
        "Estimate an unrestricted VAR with system diagnostics and optional predictive paths.",
        super::reduced::var_analysis()
    ),
    econ_schema!(
        VarianceShiftFit,
        "variance_shift_fit",
        Output,
        "Estimated proxy paths in drivers where applicable, pooled unit-variance structural shocks, impact and whitening matrices, joint diagonalization residual, per-component moment profiles, pairwise separation diagnostics and an identified flag. Equal variance profiles leave directions unresolved. Gaussian variance-ratio tests apply to external regimes only.",
        crate::variance_shifts(&super::separation::variance_shifts())?
    ),
    econ_schema!(
        VarianceShiftSpec,
        "variance_shift_spec",
        Input,
        "Identify structural shock directions from changes in innovation variances.",
        super::separation::variance_shifts()
    ),
    econ_schema!(
        VarianceTestsFit,
        "variance_tests_fit",
        Output,
        "Ordered overlapping debiased variance ratios with homoskedastic and robust two-sided normal tests, both Chow–Denning maximum absolute tests with Sidak calibration, and Wright rank, normal-score and sign tests. Simulated absolute-statistic probabilities use inclusive add-one tails. Rank permutations condition on observed ties. Optional wild results include joint and horizon-specific tests.",
        crate::variance_tests(&super::bubbles::variance_tests())?
    ),
    econ_schema!(
        VarianceTestsSpec,
        "variance_tests_spec",
        Input,
        "Test random-walk scaling jointly and by horizon using Lo–MacKinlay, Chow–Denning and Wright statistics.",
        super::bubbles::variance_tests()
    ),
    econ_schema!(
        VecmSystemFit,
        "vecm_system_fit",
        Output,
        "Rank statistics, estimated rank, adjustment and cointegration columns, invariant level product, restriction and weak-exogeneity likelihood ratios, conditional Granger tests, level coefficients and forecasts. Innovations use the maximum-likelihood divisor. Unstable transitory dynamics withhold forecasts.",
        crate::vecm_system(&super::equilibrium::vecm_system())?
    ),
    econ_schema!(
        VecmSystemSpec,
        "vecm_system_spec",
        Input,
        "Fit a Gaussian Johansen system with rank selection, subspace restrictions and forecasts.",
        super::equilibrium::vecm_system()
    ),
];
