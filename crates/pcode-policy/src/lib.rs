//! Política de capacidades, análisis de shell y auditoría encadenada.
pub mod audit;
pub mod caps;
pub mod managed;
pub mod secrets;
pub mod shell;

pub use audit::{AuditEntry, AuditError, AuditLog};
pub use caps::{Capabilities, Decision, Policy};
pub use managed::{MANAGED_ENV, ManagedPolicy, SYSTEM_POLICY, load_managed, managed_path};
pub use secrets::{SecretHit, find_secrets};
