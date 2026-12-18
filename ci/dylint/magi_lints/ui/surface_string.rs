// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// Only `ProviderUrl::redacted` and `ProviderResponse::read_diagnostic_body` may return text.

mod providers {
    pub mod provider_url {
        pub(crate) struct ProviderUrl;

        impl ProviderUrl {
            pub(crate) fn render(&self) -> String { // BAD
                String::new()
            }

            pub(crate) fn redacted(&self) -> String { // OK
                String::new()
            }
        }

        pub(crate) struct ProviderRequest;

        impl ProviderRequest {
            pub(crate) fn redacted(&self) -> String { // BAD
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
