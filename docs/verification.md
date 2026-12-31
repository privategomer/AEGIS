# Golden verification

A pass belongs to a specific operation, revision and environment. Record a failed check separately from one that could not run. Keep actor records, local paths, test logs and live evidence private. These identifiers index the sixteen goals across four kinds of verification.

Set a private, absolute `TMPDIR` and a build directory outside the checkout as shown in the project README. Run the fast Rust suite with `cargo test --locked --offline` after fetching locked dependencies. Run the disposable Git tests separately with `cargo test --locked --offline --test development -- --ignored`. CI runs both on development pull requests. Native integration requires a real client and sandbox. Hosted acceptance requires separately authorized synthetic repositories and a human owner. Fixture results below describe coverage, without certifying either environment.

## G01

**Clean setup.** Start from an empty workspace. Verify private directories, checkout, instructions and working CI before granting development access. The [golden tests](../src/golden.rs) begin at the repository protection step, after a synthetic seed and a passing check. Full creation remains open.

## G02

**Zero-change rerun.** Reapply to completed state. Check actual write counts, unchanged files and absence of duplicate invitations. [Settings tests](../src/local.rs) check file identity and the golden suite counts simulated host writes. Hosted repeat is still required.

## G03

**Interrupted recovery.** Drop a response after a successful change. Read the actual state, recheck the target and complete only the missing work. The golden suite interrupts each protection step. [Actions tests](../src/actions.rs) independently check an ambiguous workflow settings write.

## G04

**Personal guidance.** Preserve recognized compatible owner edits beneath the standard section. Check the original wording, order and a second merge. For US-04 and US-08, [guidance](../src/guidance.rs) takes an explicit private Codex directory. Its preview shows the original, proposed text, review groups and backup name. The owner chooses whether to proceed. Only recognized, independent preferences such as “Use plain language” pass automatically. Unsupported Markdown and ambiguous context go to review.

```mermaid
flowchart TD
    S([Start]) --> A[Owner inspects proposed guidance]
    A --> B{Approve these inputs?}
    B -->|Approve| D[Recheck directory and shared guide]
    B -->|Decline| C([Keep original guidance])
    D --> E[Save the original before replacing guidance]
    E --> F[Read back the result]
    F --> G{Next review?}
    G -->|Same guidance| H([Skip the write])
    G -->|Restore| I[Check the archive and active bytes before undo]
    I --> J([Undo check complete])
```

## G05

**Conflicts.** Quarantine conflicting and unfamiliar instructions for grouped owner review. Verify the original is recoverable and no disputed instruction takes effect automatically. For US-89, the original remains in a private archive. The caller must display both versions, exclude competing writers and arrange separate owner authorization. A real override file, a changed guide or newer edits block the affected transition. Restoration uses the matching archive name and reactivates its original contents, including quarantined text. File tests cover a prior absence, an empty original, partial completion and stale restoration.

## G06

**Shared engineering principles.** Point two projects to the same owner-maintained guide. Change that guide and check both fresh sessions see the change without updating either checkout. The library references one owner-maintained `ENGINEERING_PRINCIPLES.md` beside the global instructions. It verifies the guide again before application. Check actual discovery and read permissions separately in the client.

## G07

**Development identity.** Verify the owner, machine and intended repository independently. Reject missing access, substituted identities and excessive authority. The golden suite and [engine tests](../src/engine.rs) check synthetic responses. Verify the effective actor on the actual operation separately.

## G08

**Ordinary startup and restart.** Start with plain `codex` in the outer directory. Resume the same task with its edits intact. Open another task, verify its distinct writable scope and check unchanged hook trust. Observe real tool calls and resulting files. Authenticated integration remains open.

## G09

**Ordinary change.** Edit, test, commit, push, open a PR and update it. Check the tested commit, remote branch, PR head and check source after the update. [Git integration](../tests/development.rs) uses a disposable local remote. Hosted PR operations remain open.

## G10

**Worktrees and shared planning.** Use the same instructions and private plan from distinct checkouts. Check the plan update is visible and the other task stays protected. At hardening, race two saves, interrupt reconciliation and recover both changes. Git integration checks layout and sharing. Enforcement and checked saves remain open.

## G11

**Denied operations.** Check a permitted edit alongside a prohibited system change, dependency edit and outbound request. Require the specific denial and inspect independent effects using harmless controls. Test the native command and patch paths. This needs a protected client.

## G12

**Standalone development.** Run an independent fix in its own checkout and propose the tested head directly for protected review. Git integration checks the branch and local push. The ordinary client and hosted review remain open.

## G13

**Milestone development.** Use separate task branches and worktrees. Verify task PR heads, required checks and milestone ownership before integration. Open one integrated PR for the owner. Git integration checks the local topology. Actual PRs and client routing remain open.

## G14

**Protected changes.** Require passing CI from the approved app, a current independent approval, stale dismissal, no force pushes or deletion and owner-only protected updates. Compare saved and effective rules. The golden suite exercises those comparisons. On an authorized disposable target, check missing approval, failed CI, changed diff and machine denial separately. Verify an ordinary owner merge of the same approved green head.

## G15

**Retirement.** From outside a completed checkout, verify registration, preservation of work, and remaining files. Keep unmerged work and private evidence. Retire only confirmed disposable resources, then repeat. Git integration exercises the underlying operations. A guarded product workflow remains open.

## G16

**Independent reproduction.** Provision a second public synthetic project from an empty starting point. Repeat development, protected merge and setup without manual repairs. The golden suite isolates two repository fixtures and rejects crossed targets. Only two independently verified hosted runs establish acceptance.
