// This file has syntax errors - missing closing brace
pub fn malformed_function() -> String {
    let x = 42;
    if x > 0 {
        "positive"
    // Missing closing brace and return

// Another error: unclosed string
pub fn another_error() -> String {
    "unclosed string
}