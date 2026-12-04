use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub name: String,
    pub version: String,
}

pub fn load_config() -> Config {
    Config {
        name: "core".to_string(),
        version: "0.1.0".to_string(),
    }
}