use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
struct ApiResponse {
    message: String,
    data: Vec<i32>,
}

fn main() {
    let response = ApiResponse {
        message: "Hello from Rust".to_string(),
        data: vec![1, 2, 3, 4, 5],
    };
    
    let json = serde_json::to_string(&response).unwrap();
    println!("{}", json);
}