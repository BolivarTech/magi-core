// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// A client built with `Client::new` in an ordinary module.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod agent {
    pub fn make() {
        let _ = reqwest::Client::new(); // BAD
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
