// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// The real shape of `build_client`: one chain with both calls, the error mapped after `.build()`.

// Kept verbatim: each marker comment must stay on the line the lint reports.
#[rustfmt::skip]
mod providers {
    pub mod provider_url {
        pub struct HttpClient {
            inner: reqwest::Client,
        }

        pub struct BuildError;

        fn client_build_error(_: reqwest::Error) -> BuildError {
            BuildError
        }

        pub fn build_client(timeout: std::time::Duration) -> Result<HttpClient, BuildError> {
            let inner = reqwest::Client::builder()
                .timeout(timeout)
                .referer(false)
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(client_build_error)?;
            Ok(HttpClient { inner })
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
