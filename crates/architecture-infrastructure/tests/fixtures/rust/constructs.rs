use serde::Serialize;
use serde_json::*;
use std::collections::HashMap;

mod inner {
    use serde::de::Error;

    const INNER_LIMIT: u8 = 1;
}

mod external;

pub fn parse() -> usize {
    0
}

struct Point {
    x: i32,
}

trait Shape {}

const LIMIT: u32 = 1;

impl Shape for Point {
    fn area(&self) -> i32 {
        0
    }
}

fn build() -> Point {
    helper();
    Point { x: 1 }
}
