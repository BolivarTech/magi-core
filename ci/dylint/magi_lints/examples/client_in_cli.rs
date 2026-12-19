// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// The CLI provider has no business with an HTTP client.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod providers {
    pub mod claude_cli {
        pub fn f() {
            let _ = reqwest::Client::builder(); // BAD
        }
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
