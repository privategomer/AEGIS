# AEGIS

AEGIS helps a project owner prepare a protected workspace for agentic development. The goal is to start with an empty directory, run `codex` there for everyday work and review the resulting pull requests under the owner’s branch protections.

This foundation contains a Linux Rust library and synthetic tests. The library verifies reviewed inputs, workflow results and repository protections through an injected API. Test-only scenarios use an already seeded repository and a synthetic read-only profile to exercise recovery. Neither fixture selects the eventual development configuration. This revision does not install a system configuration, create repositories or grant access.

## Check the foundation

Use Linux, Git and a Rust toolchain with Cargo. The fetch step acquires dependencies. The remaining checks can run offline. Use a private temporary directory outside your checkout for test fixtures and build products.

```sh
TMPDIR="$(mktemp -d)" || exit 1
export TMPDIR
export CARGO_TARGET_DIR="$TMPDIR/target"
cargo fetch --locked
cargo build --locked --offline
cargo test --locked --offline
cargo test --locked --offline --test development -- --ignored
```

The [documentation](docs/) covers the project design and user experience. The [verification guide](docs/verification.md) distinguishes the fast regression suite, disposable Git integration, hosted CI and two-project acceptance. A local pass cannot establish the permissions of a signed-in client or the outcome of a protected merge.

See the [license](LICENSE) before distributing changes.
