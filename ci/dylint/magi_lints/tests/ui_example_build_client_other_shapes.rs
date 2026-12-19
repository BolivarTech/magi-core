// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! UI case `examples/build_client_other_shapes.rs`, in a test binary of its own: `dylint_testing` serializes its
//! runs behind a global lock, so a failing case would poison the next one in the same binary.

#[test]
fn ui_example() {
    dylint_testing::ui_test_example(env!("CARGO_PKG_NAME"), "build_client_other_shapes");
}
