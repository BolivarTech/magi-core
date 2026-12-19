// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// Inside `build_client`, a chain that sets the redirect policy but not `.referer(false)`.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod providers {
    pub mod provider_url {
        pub fn build_client() {
            let _ = reqwest::Client::builder() // BAD
                .redirect(reqwest::redirect::Policy::none())
                .build();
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
