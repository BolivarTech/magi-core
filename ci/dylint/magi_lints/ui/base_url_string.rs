// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// A provider holds its URL as the authority type, never as a `String`.

mod providers {
    pub mod subject {
        pub struct P {
            base_url: String, // BAD
            redacted_url: String, // OK
        }

        pub enum E {
            V { base_url: String }, // BAD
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
