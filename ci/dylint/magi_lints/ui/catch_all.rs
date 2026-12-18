// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// A catch-all arm over a watched enum gives a later variant the same answer in silence.

use error::ProviderError;

fn f(err: ProviderError) -> u8 {
    match err {
        ProviderError::A => 1,
        _ => 2, // BAD
    }
}

fn m(err: ProviderError) -> bool {
    matches!(err, ProviderError::A) // BAD
}

fn b(err: ProviderError) -> u8 {
    match err {
        ProviderError::A => 1,
        other => { drop(other); 2 } // BAD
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
