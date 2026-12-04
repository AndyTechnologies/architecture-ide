use core::Config;

pub fn get_api_config() -> Config {
    Config {
        name: "api".to_string(),
        version: "0.1.0".to_string(),
    }
}

pub mod handlers {
    pub fn handle_request() -> String {
        "OK".to_string()
    }
}