// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

//! UI cases under `ui/`: the ones that need no external crate.

#[test]
fn ui() {
    dylint_testing::ui_test(env!("CARGO_PKG_NAME"), "ui");
}
