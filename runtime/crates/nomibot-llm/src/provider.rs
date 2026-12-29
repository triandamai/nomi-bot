use async_trait::async_trait;

use crate::types::{LlmError, LlmEventStream, LlmRequest};

#[async_trait]
pub trait LlmProvider: Send + Sync {
    async fn complete_stream(&self, request: LlmRequest) -> Result<LlmEventStream, LlmError>;
    fn model_label(&self) -> &str;
    fn context_window(&self) -> u32;
}

#[async_trait]
pub trait EmbeddingProvider: Send + Sync {
    async fn embed(&self, text: &str) -> Result<Vec<f32>, LlmError>;
    fn dim(&self) -> usize;
}

#[derive(Debug, Clone)]
pub struct LocalHashEmbedding {
    dim: usize,
}

impl Default for LocalHashEmbedding {
    fn default() -> Self {
        Self { dim: 256 }
    }
}

impl LocalHashEmbedding {
    pub fn new(dim: usize) -> Self {
        Self { dim: dim.max(1) }
    }

    pub fn embed_sync(&self, text: &str) -> Vec<f32> {
        let mut vec = vec![0.0f32; self.dim];
        let normalized: String = text
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");

        if normalized.is_empty() {
            return vec;
        }

        let chars: Vec<char> = normalized.chars().collect();
        if chars.len() < 3 {
            self.accumulate(&mut vec, normalized.as_bytes(), 1.0);
        } else {
            for window in chars.windows(3) {
                let mut buf = [0u8; 12];
                let mut len = 0;
                for &ch in window {
                    len += ch.encode_utf8(&mut buf[len..]).len();
                }
                self.accumulate(&mut vec, &buf[..len], 1.0);
            }
            for word in normalized.split(' ') {
                if !word.is_empty() {
                    self.accumulate(&mut vec, word.as_bytes(), 1.5);
                }
            }
        }

        let norm = vec.iter().map(|v| v * v).sum::<f32>().sqrt();
        if norm > 0.0 {
            for v in &mut vec {
                *v /= norm;
            }
        }
        vec
    }

    fn accumulate(&self, vec: &mut [f32], bytes: &[u8], weight: f32) {
        let hash = fnv1a_64(bytes);
        let idx = (hash as usize) % self.dim;
        let sign = if (hash >> 63) == 0 { 1.0 } else { -1.0 };
        vec[idx] += sign * weight;
    }
}

#[async_trait]
impl EmbeddingProvider for LocalHashEmbedding {
    async fn embed(&self, text: &str) -> Result<Vec<f32>, LlmError> {
        Ok(self.embed_sync(text))
    }

    fn dim(&self) -> usize {
        self.dim
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}
