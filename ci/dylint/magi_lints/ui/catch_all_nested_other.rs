// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// A match over another enum, nested in an arm, keeps its own catch-all.

use error::ProviderError;

enum Other {
    P,
    Q,
    R,
}

fn f(err: ProviderError, o: Other) -> u8 {
    match err {
        ProviderError::A => match o {
            Other::P => 1,
            _ => 2, // OK
        },
        ProviderError::B => 3,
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
