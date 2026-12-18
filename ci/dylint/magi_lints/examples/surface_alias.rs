// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// A type alias hides nothing: the lint reads the resolved signature.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod providers {
    pub mod provider_url {
        type RawUrl = reqwest::Url;
        type Text = String;

        pub(crate) struct ProviderUrl;

        impl ProviderUrl {
            pub(crate) fn leak(&self) -> RawUrl { // BAD
                todo!()
            }

            pub(crate) fn render(&self) -> Text { // BAD
                String::new()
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
