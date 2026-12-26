//! vigil-testgen — the test sessions that every parity instrument of Vigil replays, byte for byte as C++ tools once generated them:
//!
//! * [`rng`], [`sim`], [`corpus`] — the test suites' random numbers (as MSVC draws them), movement simulator and fixed scenarios;
//!   vigil-detection's mirrored suites use them too;
//! * [`generator`] — random engine sessions;
//! * [`host`] — engine-host sessions: scenarios with the user's actions, a marks file and a history;
//! * [`plans`] — the plans vigil-parity replays: the corpus under every configuration, generated scenarios with their sinks, and
//!   marks scripts;
//! * [`services`] — utility and identity sessions with their results;
//! * [`registry`] — the part of the settings registry those plans need.
//!
//! The frozen references (tests/fixtures/engine-reference, services-reference) hold what every session gave, so a draw in another
//! order fails them. A test tool: no product links it.

pub mod corpus;
pub mod generator;
pub mod host;
pub mod plans;
pub mod registry;
pub mod rng;
pub mod services;
pub mod sim;
