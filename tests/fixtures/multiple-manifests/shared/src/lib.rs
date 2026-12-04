use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedConfig {
    pub name: String,
    pub version: String,
}

impl Default for SharedConfig {
    fn default() -> Self {
        Self {
            name: "shared".to_string(),
            version: "0.1.0".to_string(),
        }
    }
}