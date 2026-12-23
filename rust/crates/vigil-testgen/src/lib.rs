//! vigil-testgen — the test sessions every parity instrument of Vigil replays (P9_COMPLETION_PLAN.md
//! A1), byte for byte as the C++ tools generated them:
//!
//! * [`rng`], [`sim`], [`corpus`] — the C++ test suites' random numbers (as MSVC draws them), movement
//!   simulator and fixed scenarios (the C++ `tests/{sim,scenarios,corpus}.h`); vigil-detection's mirrored
//!   suites use them too;
//! * [`generator`] — random engine sessions (the C++ `tests/generator.h`);
//! * [`host`] — engine-host sessions: scenarios with the user's actions, a marks file and a history
//!   (the C++ `VigilShadow --plans`);
//! * [`plans`] — the plans vigil-parity replays: the corpus under every configuration, generated
//!   scenarios with their sinks, and marks scripts (the C++ `VigilParity --export`, `--generate`, `--marks`);
//! * [`services`] — utility and identity sessions with their results (the C++ `VigilServices --plans`);
//! * [`registry`] — the part of the settings registry those plans need.
//!
//! The C++ tools were removed after 1.0-dev.34; the frozen references (tests/fixtures/engine-reference,
//! services-reference) hold what every session gave, so a draw in another order fails them. A test tool: no product
//! links it.

pub mod corpus;
pub mod generator;
pub mod host;
pub mod plans;
pub mod registry;
pub mod rng;
pub mod services;
pub mod sim;
