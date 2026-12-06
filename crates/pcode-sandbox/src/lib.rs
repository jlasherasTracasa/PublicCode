//! Mini sandbox N1: namespaces de usuario + overlay copy-on-write + raíz de solo lectura.
pub mod apply;
pub mod bridge;
pub mod layer;
pub mod netproxy;
pub mod restrict;
pub mod run;

#[cfg(test)]
mod child_test;

pub mod worktree;
pub use layer::{Change, ChangeKind, filter_ignored, is_escape_path, read_changes};
#[cfg(unix)]
pub use bridge::bridge;
pub use netproxy::{ProxyRequest, host_allowed, parse_request_line};
pub use restrict::{LandlockRules, landlock_abi, restrict_self};
pub use run::{Network, RunStatus, Sandbox, SandboxError, SandboxSpec, tmp_base, userns_available};
pub use worktree::{default_n0, set_default_n0};
