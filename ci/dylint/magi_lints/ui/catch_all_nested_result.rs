// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// A wildcard whose type is a watched enum, at any depth and in every pattern position.

use error::ProviderError;

fn f(o: Result<u8, ProviderError>) -> u8 {
    match o {
        Ok(v) => v,
        Err(_) => 0, // BAD
    }
}

fn g(o: Result<Result<u8, ProviderError>, ()>) -> u8 {
    match o {
        Ok(Ok(v)) => v,
        Ok(Err(_)) => 1, // BAD
        Err(_) => 2, // OK (the wildcard is of type `()`)
    }
}

fn k(o: Result<u8, ProviderError>) -> u8 {
    if let Err(_) = o { 0 } else { 1 } // BAD
}

fn w(mut v: Vec<Result<u8, ProviderError>>) -> u8 {
    while let Some(Err(_)) = v.pop() {} // BAD
    0
}

fn x(mut v: Vec<ProviderError>) -> u8 {
    while let Some(ProviderError::A) = v.pop() {} // OK: the loop's own exit adds no wildcard arm
    0
}

fn l(p: (ProviderError, u8)) -> u8 {
    let (_, n) = p; // BAD
    n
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
