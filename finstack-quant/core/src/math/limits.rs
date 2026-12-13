/// Maximum live bytes in one bounded numerical workspace, including scratch
/// storage. Each kernel charges the buffers it holds simultaneously before
/// allocation. This ceiling is independent of path, node and work limits.
pub const MAX_WORKSPACE_BYTES: usize = 512_000_000;
