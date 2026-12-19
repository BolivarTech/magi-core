// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// `provider_url` handing out a URL, or an error whose text carries it.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod providers {
    pub mod provider_url {
        pub(crate) struct ProviderUrl;

        impl ProviderUrl {
            pub(crate) fn leak(&self) -> reqwest::Url { // BAD
                todo!()
            }

            pub(crate) fn raw(&self, e: reqwest::Error) -> Result<String, reqwest::Error> { // BAD
                Err(e)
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
