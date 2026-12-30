//! Versioned random streams for stochastic forecasts.
//!
//! Every stochastic forecast draws from the shared PCG64 generator on a
//! stream derived from one key: the key version, the method's exact seed, the
//! node, and the evaluation mode with its run seed and path where the run is
//! a Monte Carlo path. The key is hashed as canonical JSON, so the mapping
//! from a recorded key to a stream is replayable, and a change to it is a
//! change of [`STREAM_VERSION`].

use crate::error::{Error, Result};
use finstack_quant_core::math::random::Pcg64Rng;
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Version of the mapping from a stream key to a generator stream.
pub(crate) const STREAM_VERSION: u32 = 1;

/// One Monte Carlo path of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PathId {
    /// Seed of the Monte Carlo run.
    pub run_seed: u64,
    /// Zero-based index of the path in the run.
    pub path: u64,
}

/// The identity of one node's random stream in one run or path.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StreamKey<'a> {
    /// The forecast method's exact configured seed.
    pub seed: u64,
    /// The forecast node.
    pub node_id: &'a str,
    /// The Monte Carlo path; `None` for a single run.
    pub path: Option<PathId>,
}

/// Canonical hashed form of a [`StreamKey`]. Integers are decimal text so
/// the hash input is exact above 2^53.
#[derive(Serialize)]
struct KeyDocument<'a> {
    domain: &'static str,
    version: u32,
    seed: String,
    node_id: &'a str,
    mode: &'static str,
    run_seed: Option<String>,
    path: Option<String>,
}

impl StreamKey<'_> {
    /// The PCG64 starting state and stream selector of this key.
    pub(crate) fn derive(&self) -> Result<(u64, u64)> {
        let document = KeyDocument {
            domain: "finstack.statements.forecast_stream",
            version: STREAM_VERSION,
            seed: self.seed.to_string(),
            node_id: self.node_id,
            mode: if self.path.is_some() {
                "monte_carlo_path"
            } else {
                "single_run"
            },
            run_seed: self.path.map(|path| path.run_seed.to_string()),
            path: self.path.map(|path| path.path.to_string()),
        };
        // STATEMENTS-EVALUATION-007 fixes these domain bytes and the first
        // two big-endian words as part of the version 1 random stream. Keep
        // draws independent of the active artifact identity version.
        const STREAM_V1_DOMAIN: &[u8] = b"finstack-canon/c1\0";
        let bytes = finstack_quant_core::canonical::to_canonical_bytes(&document)
            .map_err(|error| Error::forecast(format!("cannot derive a random stream: {error}")))?;
        let digest = Sha256::new()
            .chain_update(STREAM_V1_DOMAIN)
            .chain_update(bytes)
            .finalize();
        let mut state = [0; 8];
        let mut stream = [0; 8];
        state.copy_from_slice(&digest[..8]);
        stream.copy_from_slice(&digest[8..16]);
        Ok((u64::from_be_bytes(state), u64::from_be_bytes(stream)))
    }

    /// The generator positioned at the start of this key's stream.
    pub(crate) fn rng(&self) -> Result<Pcg64Rng> {
        let (state, stream) = self.derive()?;
        Ok(Pcg64Rng::new(state, stream))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(seed: u64, node_id: &str, path: Option<PathId>) -> StreamKey<'_> {
        StreamKey {
            seed,
            node_id,
            path,
        }
    }

    #[test]
    fn every_key_component_selects_a_different_stream() {
        let path = |run_seed, path| Some(PathId { run_seed, path });
        let keys = [
            key(42, "a", None),
            key(43, "a", None),
            key(42, "b", None),
            key(42, "a", path(0, 0)),
            key(42, "a", path(1, 0)),
            key(42, "a", path(0, 1)),
            // Seeds that differ only above 2^53.
            key(9_007_199_254_740_992, "a", None),
            key(9_007_199_254_740_993, "a", None),
        ];
        let streams: Vec<_> = keys.iter().map(|key| key.derive().unwrap()).collect();
        for (index, stream) in streams.iter().enumerate() {
            assert!(!streams[..index].contains(stream), "{:?}", keys[index]);
        }
    }

    /// A recorded state and stream replay the draws without the key.
    #[test]
    fn a_recorded_stream_replays_the_draws() {
        let key = key(7, "revenue", None);
        let (state, stream) = key.derive().unwrap();
        let mut original = key.rng().unwrap();
        let mut replayed = Pcg64Rng::new(state, stream);
        for _ in 0..8 {
            assert_eq!(
                original.normal(0.0, 1.0).unwrap().to_bits(),
                replayed.normal(0.0, 1.0).unwrap().to_bits()
            );
        }
    }

    /// The version 1 mapping is pinned: changing it needs a new version.
    #[test]
    fn version_one_mapping_is_pinned() {
        assert_eq!(STREAM_VERSION, 1);
        let derived = key(42, "revenue", None).derive().unwrap();
        assert_eq!(derived, PINNED);
        let mut rng = key(42, "revenue", None).rng().unwrap();
        // Box–Muller uses platform math functions. Allow one ULP across
        // platforms while the replay test above still checks exact draw bits.
        for expected in PINNED_NORMALS {
            let actual = rng.normal(0.0, 1.0).unwrap().to_bits();
            assert!(
                actual.abs_diff(expected) <= 1,
                "normal draw bits {actual} differ from {expected} by more than one ULP"
            );
        }
        assert_eq!(std::array::from_fn(|_| rng.index(3)), PINNED_INDICES);
    }

    const PINNED_NORMALS: [u64; 3] = [
        13_832_018_856_111_886_045,
        4_595_048_052_394_679_694,
        4_605_199_554_829_406_705,
    ];
    const PINNED_INDICES: [usize; 6] = [2, 0, 0, 2, 1, 0];

    const PINNED: (u64, u64) = (3_751_829_398_131_865_565, 15_411_871_087_006_207_807);
}
