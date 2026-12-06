//! `pcoded`: demonio con JSON-RPC, eventos SSE y la página web.
pub mod approvals;
pub mod assist;
pub mod bench_api;
pub mod blame;
pub mod branches;
pub mod conflicts;
pub mod debug;
pub mod discard;
pub mod flow_api;
pub mod history;
pub mod hunks;
pub mod lsp_apply;
pub mod replace;
pub mod roots;
pub use pcode_tools::outline;
mod server;
pub mod settings;
pub mod skills_api;
pub mod stash;
pub mod test_discovery;
pub mod test_results;
pub mod test_runners;
pub mod web_assets;
pub mod web_session;
pub mod workspace;

pub use approvals::ApprovalBroker;
pub use server::{AppState, router, serve, serve_listener};
