//! Deterministic utility example with a per-period discount factor of 0.98. Zero growth and
//! inflation remove variation in the discount curve.

pub(super) fn spec() -> crate::UtilitySpec {
    crate::UtilitySpec {
        discount: 0.98,
        risk_aversion: 2.0,
        elasticity: 1.5,
        mean_growth: 0.0,
        growth_volatility: 0.0,
        persistence: 0.0,
        news_volatility: 0.0,
        growth_points: 1,
        volatility: None,
        inflation: 0.0,
        inflation_loading: 0.0,
        inflation_growth: 0.0,
        inflation_news: 0.0,
        inflation_volatility: 0.0,
        quadrature: 5,
        periods: 2,
        annualization: 1,
        leverage: 1.0,
        tolerance: 1e-12,
        max_iterations: 2000,
    }
}
