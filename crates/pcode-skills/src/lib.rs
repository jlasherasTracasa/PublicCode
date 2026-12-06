//! Skills: registro, contrato y exportación a cada agente.
pub mod agent_defs;
pub mod contract;
pub mod custom_commands;
pub mod distill;
pub mod export;
pub mod instructions;
pub mod lint_security;
pub mod quarantine;
pub mod registry;

pub use agent_defs::{AgentDef, load_agents};
pub use contract::{Contract, Field, lint, parse_contract};
pub use custom_commands::{CustomCommand, load_commands};
pub use distill::{AttemptPair, distill_prompt, extract_skill_md};
pub use export::{Target, check, export};
pub use instructions::{GENERATED_HEADER, ensure_claude_import, render_derived, sync_instructions};
pub use lint_security::{SecurityFinding, lint_security};
pub use quarantine::{list_quarantine, quarantine_dir, write_quarantine};
pub use registry::{Registry, Skill, SkillError, parse_skill_md};
