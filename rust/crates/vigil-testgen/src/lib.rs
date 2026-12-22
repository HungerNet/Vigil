//! vigil-testgen — the test sessions every parity instrument of Vigil replays (P9_COMPLETION_PLAN.md
//! A1), byte for byte as the C++ tools generated them:
//!
//! * [`rng`], [`sim`], [`corpus`] — the C++ test suites' random numbers (as MSVC draws them), movement
//!   simulator and fixed scenarios (tests/sim.h, scenarios.h, corpus.h); vigil-detection's mirrored
//!   suites use them too;
//! * [`generator`] — random engine sessions (tests/generator.h);
//! * [`host`] — engine-host sessions: scenarios with the user's actions, a marks file and a history
//!   (`VigilShadow --plans`);
//! * [`plans`] — the plans vigil-parity replays: the corpus under every configuration, generated
//!   scenarios with their sinks, and marks scripts (`VigilParity --export`, `--generate`, `--marks`);
//! * [`services`] — utility and identity sessions with their results (`VigilServices --plans`);
//! * [`registry`] — the part of the settings registry those plans need.
//!
//! A test tool: no product links it.

pub mod corpus;
pub mod generator;
pub mod host;
pub mod plans;
pub mod registry;
pub mod rng;
pub mod services;
pub mod sim;
