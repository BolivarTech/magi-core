// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// A struct declared outside `provider_url` carries the URL out when the module returns it.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod providers {
    pub(crate) mod claude {
        pub(crate) struct Leak(pub(crate) reqwest::Url);

        pub(crate) struct Plain(pub(crate) u16);
    }

    pub mod provider_url {
        use super::claude::{Leak, Plain};

        pub(crate) struct ProviderResponse {
            inner: reqwest::Response,
        }

        pub(crate) struct ProviderUrl;

        impl ProviderUrl {
            pub(crate) fn wrapped(&self) -> Leak { // BAD
                todo!()
            }

            pub(crate) fn nested(&self) -> Option<Leak> { // BAD
                todo!()
            }

            pub(crate) fn plain(&self) -> Plain { // OK: nothing inside carries a URL
                todo!()
            }

            pub(crate) fn response(&self) -> ProviderResponse { // OK: declared here; only its outside-visible fields are watched, the private one is not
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
