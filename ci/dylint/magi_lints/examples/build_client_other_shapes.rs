// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// Inside `build_client`: the first well-formed chain is exempt and every other client call fires.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod providers {
    pub mod provider_url {
        pub fn build_client(flag: bool) {
            let _ = reqwest::Client::builder() // OK (the first well-formed chain)
                .referer(false)
                .redirect(reqwest::redirect::Policy::none())
                .build();
            let _ = reqwest::Client::builder() // BAD (a second chain, well formed too)
                .referer(false)
                .redirect(reqwest::redirect::Policy::none())
                .build();
            let _ = reqwest::get("http://x"); // BAD
            let _ = reqwest::Client::builder() // BAD (`referer` with a value that is not a literal)
                .referer(flag)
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
