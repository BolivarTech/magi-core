// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2027-03-30

// A derived impl builds every variant (`clone`), and it is not a door.

mod error {
    #[derive(Clone, Debug)]
    pub enum ProviderError {
        Http { s: u8 },
        External {},
    }
}

mod orchestrator {
    pub enum ModelOutcome {
        X,
    }
}

fn main() {}
