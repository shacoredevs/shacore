//! In-memory and HNSW vector indices for retrieval/agent memory.

pub trait VectorIndex {
    fn upsert(&mut self, id: &str, embedding: &[f32]);
    fn query(&self, embedding: &[f32], top_k: usize) -> Vec<String>;
}
