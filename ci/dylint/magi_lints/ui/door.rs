// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// The only variant a public function of `error` may build is `External`.

mod error {
    pub enum ProviderError {
        Http { s: u16 },
        Network {},
        External {},
    }

    impl ProviderError {
        pub fn http(s: u16) -> Self {
            Self::Http { s } // BAD
        }

        pub(crate) fn net() -> Self {
            Self::Network {} // OK
        }

        pub fn external() -> Self {
            Self::External {} // OK
        }
    }

    impl From<u8> for ProviderError {
        fn from(_: u8) -> Self {
            Self::Http { s: 0 } // BAD
        }
    }

    fn helper() -> ProviderError { ProviderError::Http { s: 1 } } // OK (private)

    pub fn via_helper() -> ProviderError { helper() } // BAD
}

mod orchestrator {
    pub enum ModelOutcome {
        X,
    }
}

fn main() {}
