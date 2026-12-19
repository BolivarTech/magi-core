// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// An inner allow counts where it applies: the crate root is outside `providers::provider_url`.
#![allow(clippy::disallowed_methods)] // BAD

mod providers {
    pub mod provider_url {
        #![allow(clippy::disallowed_types)] // BAD

        pub fn build_client() {}
    }

    pub mod claude {
        #![allow(clippy::disallowed_types)] // BAD

        pub fn f() {}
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
