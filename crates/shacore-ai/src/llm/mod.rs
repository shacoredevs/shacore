//! Local ONNX (`ort`) and remote API routers (OpenAI/Anthropic) behind one
//! uniform interface.

pub trait LlmProvider {
    fn complete(&self, prompt: &str) -> anyhow::Result<String>;
}
