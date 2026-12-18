// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// An opaque or wrapped return type is walked all the way down.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod providers {
    pub mod provider_url {
        pub(crate) struct ProviderUrl;

        impl ProviderUrl {
            pub(crate) fn later(&self) -> impl std::future::Future<Output = reqwest::Url> { // BAD
                async { reqwest::Url::parse("http://x").expect("a valid URL") }
            }

            pub(crate) fn wrapped(&self) -> Option<reqwest::Url> { // BAD
                None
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
