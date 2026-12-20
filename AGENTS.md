# AGENTS.md

Read the [fleet creed](https://github.com/laputa-systems/stuff/blob/main/docs/charter.md), [roadmap](docs/roadmap.md) and [battle contract](docs/battle-contract.md) before changing architecture. Tier 3 means independent development is permitted, including heavy WIP, not that the fleet must assign it strategic resources.

- Reuse and qualify upstream components before rewriting; pin sources and preserve license/NOTICE obligations. Distinguish code, datasets, weights and game assets; do not import or redistribute material without documented rights.
- Rust-first native runtime for macOS arm64 and Linux musl (x86_64/arm64); XSH and Buildlib for orchestration/builds when supported. Keep Showdown/Node and ML tooling outside the production hot path. Do not introduce mandatory cloud services, Python runtime, a web UI, or heavyweight framework.
- The sole truth about support is an evidence-backed format/backend matrix. Never silently substitute mechanics, illegal teams, hidden information or approximate rules.
- Test the contract first, then differential mechanics, adversarial observation isolation, deterministic replay, bounded resource use, and performance on target hardware. Preserve original fixtures and report divergences.
- Record reproducible benchmarks, revisions, seeds, CPU budgets, failures and uncertainty. No performance or strength claim without evidence; no fake million-game runs.
- Keep the next milestone actionable in the roadmap; prefer a thin vertical slice over scaffolding. No unsolicited paid compute, online ladder automation, or Tier 1 diversion.
