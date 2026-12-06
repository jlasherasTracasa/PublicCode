//! Modelos: tipos neutros, proveedores y conversión de formatos.
pub mod anthropic;
pub mod discover;
pub mod gemini;
pub mod image;
pub mod local_engine;
pub mod mock;
pub mod openai;
pub mod openai_http;
pub mod pricing;
pub mod provider;
pub mod repair;
pub mod retry;
pub mod sse;
mod stream;
pub mod types;

pub use anthropic::AnthropicProvider;
pub use gemini::GeminiProvider;
pub use image::ImagePart;
pub use local_engine::Engine;
pub use mock::MockProvider;
pub use openai_http::OpenAiCompatProvider;
pub use pricing::{Price, cost_usd};
pub use provider::{ModelError, Provider};
pub use retry::RetryProvider;
pub use types::*;
