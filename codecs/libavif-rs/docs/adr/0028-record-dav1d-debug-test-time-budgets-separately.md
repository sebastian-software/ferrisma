# Record dav1d Debug test time budgets separately

Status: Accepted (finalized 2026-11-26 as a living record, owner decision)

> **2026-12-27: historical.** The runner of the original corpus with the port
> (`tools/run_dav1d_tests.py`) is removed with the C interface of
> `ferrisma-dav1d` ([ADR 0059](0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)). The package `oracle` decodes these streams
> without a time limit per stream, and once with the debug assertions in an
> optimized build. The unoptimized build only runs the crate's own tests.

Keep normal unoptimized Rust Debug code generation and all original test inputs,
commands, assertions, and expected hashes. The initial Debug corpus run passed
1,708 tests and reached the original wall-clock limit in three tests. Allow an
explicit timeout multiplier for subsequent bounded execution, recording both
the original budget and the multiplier for every case. Treat timeouts as failed
executions and retain the original-limit result separately; a longer budget is
behavioral evidence and does not establish performance parity.
