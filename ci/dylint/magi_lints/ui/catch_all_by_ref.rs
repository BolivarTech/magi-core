// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// A scrutinee taken by reference is the same watched enum.

use error::ProviderError;

fn f(err: &ProviderError) -> bool {
    match err {
        ProviderError::A => true,
        _ => false, // BAD
    }
}

mod error {
    pub enum ProviderError {
        A,
        B,
    }
}

mod orchestrator {
    pub enum ModelOutcome {
        X,
    }
}

fn main() {}
