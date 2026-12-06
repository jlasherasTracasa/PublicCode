//! Flujos de tareas: DAG, estado por eventos, planificación, aceptación, reintentos, integración, CI.
pub mod accept;
pub mod board;
pub mod brief;
pub mod budget;
pub mod ci;
pub mod dag;
pub mod events;
pub mod integrate;
pub mod lint;
pub mod pairs;
pub mod report;
pub mod retry;
pub mod runner;
pub mod scheduler;
pub mod scope;
pub mod split;
pub mod task;
pub mod trajectory;

pub use brief::{Brief, parse_brief};
pub use dag::Dag;
pub use events::{FlowEvent, FlowState, TaskState};
pub use pairs::{Candidate, distill_candidates};
pub use task::{Mode, TaskDef};
pub use trajectory::{EXPORT_VERSION, TqsParts, export_jsonl, tqs};
