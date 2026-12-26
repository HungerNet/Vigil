# Finished plans and reports

What was planned and done, as it was written then. Nothing here is kept up to date: what holds today is in [docs](../), what comes next in the
[roadmap](../../ROADMAP.md). The code's comments name some of these files with a paragraph (`P9_PLAN.md §4.4`): it is the one here.

## From C++ to Rust (1.0-dev.10 to 1.0-dev.36)

The study and the rules for all of it: [RUST_PLAN.md](RUST_PLAN.md). Then, part by part:

| Part | What | Plans | Reports |
|---|---|---|---|
| P1, P2 | The engine's settings by themselves; the Rust tools and file formats | [P1](P1_PLAN.md) · [P2](P2_PLAN.md) | [P1 P2](RUST_P1_P2_REPORT.md) |
| P3 | The detection engine in Rust, compared with the C++ one | [P3](P3_PLAN.md) · [P3A](P3A_PLAN.md) · [P3B](P3B_PLAN.md) | [P3A](RUST_P3A_REPORT.md) · [P3B](RUST_P3B_REPORT.md) |
| P4 | The Rust engine in the DLL, beside the C++ one | [P4](P4_PLAN.md) | [P4](RUST_P4_REPORT.md) |
| P5 | The Rust engine decides; the C++ engine removed | [P5](P5_PLAN.md) · [P5 COMPLETION](P5_COMPLETION_PLAN.md) | [P5](RUST_P5_REPORT.md) · [P5 COMPLETION](RUST_P5_COMPLETION_REPORT.md) |
| P6, P7A | The utilities and identity tools | [P6](P6_PLAN.md) · [P7](P7_PLAN.md) · [P7A COMPLETION](P7A_COMPLETION_PLAN.md) | [P6](RUST_P6_REPORT.md) · [P7A](RUST_P7A_REPORT.md) · [P7A COMPLETION](RUST_P7A_COMPLETION_REPORT.md) |
| P7B, P7C | The interface: its toolkit, then its pages | [P7B](P7B_PLAN.md) · [P7C](P7C_PLAN.md) · [P7C COMPLETION](P7C_COMPLETION_PLAN.md) | [P7B](RUST_P7B_REPORT.md) · [P7C](RUST_P7C_REPORT.md) · [P7C COMPLETION](RUST_P7C_COMPLETION_REPORT.md) |
| P7D | The runtime asks the Rust engine itself | [P7D](P7D_PLAN.md) · [P7D COMPLETION](P7D_COMPLETION_PLAN.md) | [P7D](RUST_P7D_REPORT.md) · [P7D COMPLETION](RUST_P7D_COMPLETION_REPORT.md) |
| P8 | The launcher | [P8](P8_PLAN.md) · [P8 COMPLETION](P8_COMPLETION_PLAN.md) | [P8](RUST_P8_REPORT.md) · [P8 COMPLETION](RUST_P8_COMPLETION_REPORT.md) |
| P9 | The game runtime | [P9](P9_PLAN.md) · [P9 COMPLETION](P9_COMPLETION_PLAN.md) | [P9](RUST_P9_REPORT.md) · [P9 COMPLETION](RUST_P9_COMPLETION_REPORT.md) |
| P10 | The entry into the game and the hooks: no C++ left | [P10](P10_PLAN.md) | [P10](RUST_P10_REPORT.md) |

## Before that

| Version | Plan | Report |
|---|---|---|
| 2.0, the new beginning under the name Vigil | [PLAN-2.0.md](PLAN-2.0.md) | [Summary](IMPLEMENTATION_SUMMARY.md) · [the new detection](DETECTION_REDESIGN.md) · [what was removed](FEATURE_REMOVAL.md) · [the new name](REBRAND_REPORT.md) |
| 1.0-dev.7 | [PLAN-polish.md](PLAN-polish.md) | [POLISH_REPORT.md](POLISH_REPORT.md) |
| 1.0-dev.8 | [PLAN-quality.md](PLAN-quality.md) | [QUALITY_REPORT.md](QUALITY_REPORT.md) |
| 1.0-dev.9 | [PLAN.md](PLAN.md) | [FINAL_REPORT.md](FINAL_REPORT.md) |
