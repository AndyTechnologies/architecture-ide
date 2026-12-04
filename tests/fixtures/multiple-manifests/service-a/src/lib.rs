use shared::SharedConfig;

pub struct ServiceA {
    config: SharedConfig,
}

impl ServiceA {
    pub fn new() -> Self {
        Self {
            config: SharedConfig::default(),
        }
    }

    pub fn run(&self) -> String {
        format!("Service A running with config: {}", self.config.name)
    }
}