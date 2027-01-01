# AEGIS

AEGIS helps a project owner prepare a protected workspace for agentic development. The goal is to start with an empty directory, run `codex` there for everyday work and review the resulting pull requests under the owner’s branch protections.

This foundation contains a Linux Rust library and synthetic tests. The library verifies reviewed inputs, workflow results and repository protections through an injected API. Test-only scenarios use an already seeded repository and a synthetic read-only profile to exercise recovery. Neither fixture selects the eventual development configuration. This revision does not install a system configuration, create repositories or grant access.

## Try System Setup with sample instructions

This Linux preview uses a temporary folder. It needs no sign-in, installation or access to your own instructions. It demonstrates file changes and recovery. It does not start Codex, grant access or change your settings.

1. From this repository on GitHub, select the revision to try, choose **Code** and **Download ZIP**, then extract it. Open a terminal in the extracted folder containing `Cargo.toml`. With Git and a recent stable Rust toolchain available, run `cargo fetch --locked` to download the pinned dependencies
2. Run `cargo run --locked --offline --bin guide-preview`. Read the current and proposed `AGENTS.md` files. The sample keeps plain language, flags direct pushes to main and sets the weekly summary aside for review
3. Press Enter to decline. Check that the original sample stayed active and the temporary files were removed. Run the same command again
4. Type `apply` and press Enter. Expect confirmation that the proposal and recovery copy both match the preview
5. Type `repeat` and press Enter. Check that setup reports no further writes, then read the undo preview
6. Type `undo` and press Enter. Expect the original instructions back byte for byte, followed by confirmation of cleanup

Press Enter at any prompt to finish. A forced interruption can leave the temporary sample in the folder printed at startup. Inspect the enclosing `aegis-guide-preview-...` folder before removing only that sample. If something surprised you, report the step, expected result and actual result without sharing personal instructions.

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
