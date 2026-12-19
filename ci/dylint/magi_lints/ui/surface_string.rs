// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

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

        pub(crate) struct Restricted;

        impl Restricted {
            pub(super) fn to_parent(&self) -> String { // BAD: visible to `providers`
                String::new()
            }

            pub(in crate::providers) fn to_path(&self) -> String { // BAD: visible to `providers`
                String::new()
            }

            pub(in crate::providers::provider_url) fn kept(&self) -> String { // OK: stays inside
                String::new()
            }

            fn private(&self) -> String { // OK (private)
                String::new()
            }
        }

        pub(crate) mod deep {
            pub(super) fn up_one() -> String { // OK: visible to `provider_url` only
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
