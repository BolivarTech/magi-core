// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// A crate-visible field that holds a client hands out everything the client can print.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod providers {
    pub mod provider_url {
        pub(crate) struct HttpClient {
            pub(crate) inner: reqwest::Client, // BAD
        }

        pub(crate) struct Kept {
            inner: reqwest::Client, // OK (private)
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
