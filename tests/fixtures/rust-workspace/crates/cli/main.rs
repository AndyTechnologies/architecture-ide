use api::get_api_config;
use core::load_config;

fn main() {
    let api_config = get_api_config();
    let core_config = load_config();
    
    println!("API: {} v{}", api_config.name, api_config.version);
    println!("Core: {} v{}", core_config.name, core_config.version);
}