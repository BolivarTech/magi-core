// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// The free function `reqwest::get` builds a client of its own.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod agent {
    pub fn fetch() {
        let _ = reqwest::get("http://x"); // BAD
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
