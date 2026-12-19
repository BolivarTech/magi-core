// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// An `async fn` is judged by its declared output, not by the future the compiler builds.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod providers {
    pub mod provider_url {
        pub(crate) struct ProviderUrl;

        impl ProviderUrl {
            pub(crate) async fn leak_url(&self) -> reqwest::Url { // BAD
                todo!()
            }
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
