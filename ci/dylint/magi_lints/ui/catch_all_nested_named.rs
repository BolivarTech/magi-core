// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// Named bindings, rests, parameters and `for` patterns classify nothing: none of them fires.

use error::ProviderError;

fn f(o: Result<u8, ProviderError>) -> u8 {
    match o {
        Ok(v) => v,
        Err(ProviderError::A) => 1,
        Err(ProviderError::B) => 2,
    }
}

fn g(o: Result<u8, ProviderError>) -> u8 {
    match o {
        Ok(v) => v,
        Err(e) => e.code(),
    }
}

struct S {
    e: ProviderError,
    n: u8,
}

fn h(s: S) -> u8 {
    let S { n, .. } = s;
    n
}

fn p(_: ProviderError) -> u8 {
    0
}

fn q(v: Vec<ProviderError>) -> usize {
    let mut n = 0;
    for _ in v {
        n += 1;
    }
    n
}

fn r() -> usize {
    let c = |_: ProviderError| 1usize;
    c(ProviderError::A)
}

mod error {
    pub enum ProviderError {
        A,
        B,
    }

    impl ProviderError {
        pub fn code(&self) -> u8 {
            match self {
                ProviderError::A => 1,
                ProviderError::B => 2,
            }
        }
    }
}

mod orchestrator {
    pub enum ModelOutcome {
        X,
    }
}

fn main() {}
