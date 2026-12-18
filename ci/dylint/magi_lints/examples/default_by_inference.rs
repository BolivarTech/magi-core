// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// A client built through `Default`, with the type written only on the binding.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod agent {
    pub fn make() {
        let _c: reqwest::Client = Default::default(); // BAD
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
