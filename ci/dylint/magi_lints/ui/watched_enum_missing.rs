// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// A watched enum that no longer resolves would make the lint a silent no-op.

mod error {
    pub enum ProviderError {
        A,
        B,
    }
}

fn main() {}
