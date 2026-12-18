// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// A watched enum that no longer resolves would make the lint a silent no-op.

mod error {
    pub enum ProviderError {
        A,
        B,
    }
}

fn main() {}
