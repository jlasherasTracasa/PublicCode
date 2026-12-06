//! Bucle del agente con política, auditoría, presupuestos, hook de parada y detector de atasco.
pub mod agent;
pub mod ask;
pub mod board;
pub mod checkpoint;
pub mod compact;
pub mod compress;
pub mod context;
pub mod early_stop;
pub mod memory;
pub mod roles;
pub mod script;
pub mod stop_hook;
pub mod stuck;
pub mod subagent;

pub use agent::*;
pub use ask::{AskMode, AskState};
pub use board::Board;
pub use checkpoint::{Checkpoints, FileChange, TurnInfo};
pub use context::ContextLedger;
pub use early_stop::Experience;
pub use stop_hook::{StopHook, run_acceptance};
pub use subagent::{DelegateTool, SubagentSpec};
