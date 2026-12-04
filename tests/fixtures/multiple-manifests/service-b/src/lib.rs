use shared::SharedConfig;

pub struct ServiceB {
    config: SharedConfig,
}

impl ServiceB {
    pub fn new() -> Self {
        Self {
            config: SharedConfig::default(),
        }
    }

    pub fn run(&self) -> String {
        format!("Service B running with config: {}", self.config.name)
    }
}