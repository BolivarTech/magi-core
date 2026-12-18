// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = magi_core::__fuzz::native_into_completion(data);
});
