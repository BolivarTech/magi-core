// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! The `in_both_modes!` macro shared by the rotation and probe integration suites.

/// Runs one async test body once per dispatch mode, as `<name>::parallel` and `<name>::serial`.
///
/// The body is an `async fn(DispatchMode)`. The expansion names `DispatchMode` and `SerialOrder`
/// without a path, so the file that expands it must have both in scope (for instance through
/// `use magi_core::prelude::*;`). It uses the real clock: nothing in these suites sleeps, times
/// out or reads `Instant`, so pausing the clock would change their runtime for no test that
/// needs it.
macro_rules! in_both_modes {
    ($name:ident, $body:ident) => {
        mod $name {
            use super::*;
            #[tokio::test]
            async fn parallel() {
                super::$body(DispatchMode::Parallel).await
            }
            #[tokio::test]
            async fn serial() {
                super::$body(DispatchMode::Serial(SerialOrder::default())).await
            }
        }
    };
}
