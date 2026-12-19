// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

// Ways to switch the net off that a plain name match would miss.

#![allow(renamed_and_removed_lints)]

#[allow(clippy::disallowed_method)] fn a() {} // BAD: the old name of `disallowed_methods`
#[allow(clippy::disallowed_type)] fn b() {} // BAD: the old name of `disallowed_types`
#[cfg_attr(not(dylint_lib = "magi_lints"), allow(clippy::disallowed_methods))] fn c() {} // BAD
#[cfg_attr(dylint_lib = "magi_lints", deny(clippy::disallowed_methods))] fn d() {} // OK
#[cfg_attr(clippy, allow(clippy::disallowed_methods))] fn e() {} // BAD: only clippy-driver sets it
#[cfg_attr(feature = "off", allow(clippy::disallowed_types))] fn f() {} // BAD: off in this run
#[cfg_attr(any(), cfg_attr(all(), expect(clippy::disallowed_method)))] fn g() {} // BAD: nested
#[cfg_attr(clippy, allow(clippy::all))] fn h() {} // BAD: a group that covers the net
#[cfg_attr(clippy, allow(clippy::needless_return))] fn i() {} // OK: not a net lint
#[cfg_attr(all(), cfg_attr(all(), allow(dead_code)))] fn l() {} // OK: nested, read back, no net lint

// A `cfg_attr` whose arguments arrive as a macro fragment cannot be read back from its source text.
macro_rules! hide {
    ($a:meta) => {
        #[cfg_attr(clippy, $a)] fn j() {}
    };
}
hide!(allow(clippy::disallowed_methods)); // BAD: unreadable, so reported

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
