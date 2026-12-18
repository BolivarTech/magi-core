// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// The production shape: one inner allow of types and one outer allow of methods, both in
// `providers::provider_url`.

mod providers {
    pub mod provider_url {
        #![allow(clippy::disallowed_types)] // OK

        #[allow(clippy::disallowed_methods)] pub fn build_client() {} // OK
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
