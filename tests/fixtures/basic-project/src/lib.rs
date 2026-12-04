//! Basic Rust package fixture.

pub fn hello() -> String {
    "Hello, world!".to_string()
}

pub mod utils {
    pub fn add(a: i32, b: i32) -> i32 {
        a + b
    }
}