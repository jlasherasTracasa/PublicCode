//! Skills: registro, contrato y exportación a cada agente.
pub mod agent_defs;
pub mod contract;
pub mod custom_commands;
pub mod export;
pub mod lint_security;
pub mod registry;

pub use agent_defs::{AgentDef, load_agents};
pub use contract::{Contract, Field, lint, parse_contract};
pub use custom_commands::{CustomCommand, load_commands};
pub use export::{Target, check, export};
pub use lint_security::{SecurityFinding, lint_security};
pub use registry::{Registry, Skill, SkillError, parse_skill_md};
