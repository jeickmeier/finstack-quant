//! Shared two-series error correction example. The rank-one relation is normalized on y and
//! the structural request uses Gonzalo–Ng identification.

use crate::{JohansenCase, SvecMethod, SvecSpec, VecmRank, VecmSystemSpec};
pub(super) fn vecm_system() -> VecmSystemSpec {
    VecmSystemSpec {
        levels: vec![
            vec![1., 3.],
            vec![3., 2.],
            vec![2., 4.],
            vec![2., 2.],
            vec![5., 3.],
            vec![7., 6.],
            vec![6., 7.],
            vec![8., 7.],
            vec![6., 6.],
            vec![5., 4.],
            vec![7., 5.],
            vec![9., 8.],
        ],
        names: vec!["y".into(), "x".into()],
        lags: 2,
        case: JohansenCase::Constant,
        rank: VecmRank::Fixed { rank: 1 },
        normalization: vec!["y".into()],
        alpha_basis: None,
        beta_basis: None,
        horizon: 2,
    }
}
pub(super) fn svec() -> SvecSpec {
    SvecSpec {
        system: vecm_system(),
        method: SvecMethod::GonzaloNg,
    }
}
