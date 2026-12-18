// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// A correct chain split over two statements: rejected on purpose, the lint reads one chain only.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod providers {
    pub mod provider_url {
        pub fn build_client() {
            let b = reqwest::Client::builder(); // BAD
            let _ = b
                .referer(false)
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
