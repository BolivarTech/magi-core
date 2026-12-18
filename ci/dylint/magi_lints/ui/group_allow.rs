// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// An allow that switches the net off without naming it, or from outside its site.

#[allow(clippy::all)] fn a() {} // BAD
#[allow(clippy::style)] fn b() {} // BAD
#[allow(warnings)] fn c() {} // BAD
#[allow(clippy::needless_return)] fn d() {} // OK
#[cfg_attr(all(), allow(clippy::disallowed_methods))] fn e() {} // BAD
#[allow(clippy::disallowed_methods, clippy::disallowed_types)] fn g() {} // BAD
#[cfg_attr(any(), allow(clippy::disallowed_methods))] fn h() {} // BAD: conditional
#[expect(clippy::disallowed_methods)] fn x() {} // BAD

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
