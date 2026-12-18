// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// Two ways to switch the net off that a plain name match would miss.

#![allow(renamed_and_removed_lints)]

#[allow(clippy::disallowed_method)] fn a() {} // BAD: the old name of `disallowed_methods`
#[allow(clippy::disallowed_type)] fn b() {} // BAD: the old name of `disallowed_types`
#[cfg_attr(not(dylint_lib = "magi_lints"), allow(clippy::disallowed_methods))] fn c() {} // BAD
#[cfg_attr(dylint_lib = "magi_lints", deny(clippy::disallowed_methods))] fn d() {} // OK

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
