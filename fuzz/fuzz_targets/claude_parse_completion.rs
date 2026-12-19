// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = magi_core::__fuzz::claude_parse_completion(data);
});
