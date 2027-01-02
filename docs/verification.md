# Golden verification

A golden invariant describes an outcome someone can check on a specific revision. For example, a successful task push and a refused protected update exercise different permissions. Each needs its own observation from the system that enforces it.

## How to judge a run

**Proposed evaluation procedure.** Choose one scenario, its target and its required verification layer before running it. Compare each expected effect with independent evidence from that layer. A confirmed violation takes precedence even when other evidence is missing.

```mermaid
flowchart TD
    S([Start one scenario]) --> A[Compare evidence with the expected effects]
    A --> F{Confirmed violation?}
    F -->|No| E{Evidence complete?}
    F -->|Yes| X([Failed])
    E -->|Yes| R{Required runs complete?}
    E -->|No| U([Unverified evidence])
    R -->|Yes| V([Verified in scope])
    R -->|No| W([Unverified run count])
```

Keep the expected operation, exact revision, actor, target, starting state, layer, attempts and independent before/after observations together in a private record. A refusal needs a permitted control, an attributed denial and an independent check of the affected resource. A client message alone, a stale check, an unrelated actor or an interrupted measurement leaves the claim unverified. A confirmed forbidden effect fails the scenario immediately. Preserve every failed or inconclusive attempt. After a correction, start a separately recorded evaluation.

## How much repetition counts

**Routine regression screen.** For a repeatable scenario, propose 3/3 fresh runs with complete matching observations. Use the same revision, conditions and scenario, starting from a newly prepared baseline each time. For a rerun scenario, apply twice inside each fresh run. Count a resumed or replayed run once. Two clean runs leave the screen unverified. Three clean runs plus an earlier failure in the same evaluation leave it failed. Three is a small screen for obvious inconsistency. It establishes no population success rate. Every deterministic safety check must pass on every applicable attempt.

**M4 acceptance.** Provision two independent public synthetic projects from empty starts without manual repairs. Check normal development, a protected owner merge and a zero-change rerun separately for each. Three runs on a single project cannot supply the second project. Hosted provisioning and owner actions require separate authorization.

**Formal reliability example.** A different question is whether the per-scenario probability of success is at least 95%. With independent, identically distributed Bernoulli trials from a specified population and a sample size fixed in advance, 59/59 successes give a one-sided exact 95% lower confidence bound just above 95%. The all-success lower bound is `0.05^(1/n)`. At 58 successes out of 58 it is still below 95%. Repeated runs on one machine may share failure causes. This example makes no reliability claim and adds no acceptance requirement.

## Where to collect evidence

| Layer | What it can establish |
| --- | --- |
| Fast | Deterministic Rust checks exercise a synthetic state, decision or failure path |
| Integration | Disposable Git repositories establish local Git effects. A protected native client is needed to observe actual tool permissions, startup and restart |
| CI | The designated check runs the automated suites on the reviewed revision. Its scope is the scope of the tests it ran |
| Hosted | Separately authorized synthetic projects exercise actual provisioning, identities, permissions, checks, human review and protected merges |

Set a private absolute `TMPDIR` and build directory outside the checkout as described in the project README. Run `cargo test --locked --offline` and `cargo test --locked --offline --test development -- --ignored` after fetching locked dependencies. CI runs both suites. The entries below describe coverage available in this foundation. Live results and project-specific evidence belong in the private evaluation record.

## G01

**Clean setup.** From an empty workspace, find the private directories, checkout, instructions and working CI. Verify protections before granting development access.

**Enforcement.** Project Setup creates and checks local state. GitHub enforces repository access and protections. **Layers.** Fast, Integration, CI, Hosted.

**Evidence and gap.** The [golden tests](../src/golden.rs) start at the protection step with a synthetic seed and a passing check. Complete creation and onboarding from empty state remain unverified.

## G02

**Zero-change rerun.** Apply setup again. Observe zero writes, stable file identity, unchanged hosted settings and no duplicate invitations.

**Enforcement.** Setup compares observed state before writing. Local filesystem and GitHub readback expose its effects. **Layers.** Fast, Integration, CI, Hosted.

**Evidence and gap.** [Settings tests](../src/local.rs) check local file identity. Golden tests count simulated host writes. A complete provisioned project still needs an observed rerun.

## G03

**Interrupted recovery.** Drop a response after an effective change. Resume against the same target, finish only missing changes and compare final state and writes with an uninterrupted run.

**Enforcement.** Setup rechecks the target and reconciles local or GitHub state before the next change. **Layers.** Fast, Integration, CI, Hosted.

**Evidence and gap.** Golden tests interrupt each protection step. [Actions tests](../src/actions.rs) exercise an ambiguous settings write. Full provisioning and recovery on an authorized target remain unverified.

## G04

**Personal guidance.** After merging recognized compatible edits, compare their original wording and order beneath the standard section. Repeat and compare file contents again.

**Enforcement.** System Setup preserves compatible instructions when writing the managed section. The owner controls activation. **Layers.** Fast, Integration, CI.

**Evidence and gap.** Disposable file tests check merging and a second run without changes. Confirm separately which instructions a fresh client session actually uses.

For US-04 and US-08, [guidance](../src/guidance.rs) takes an explicit private Codex directory. Its preview shows the original, proposed text, review groups and backup name. The owner chooses whether to proceed. Only recognized, independent preferences such as “Use plain language” pass automatically. Unsupported Markdown and ambiguous context go to review.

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

**Conflicts.** Submit conflicting and unfamiliar instructions. Observe grouped owner review, a recoverable original and no automatic activation of disputed text.

**Enforcement.** System Setup quarantines disputed instructions. The owner resolves them. **Layers.** Fast, Integration, CI.

**Evidence and gap.** File tests compare active text with the archived original. An unfamiliar introduction can qualify the whole document, so even a familiar section following it waits for review. Verify the review experience and effective instructions separately.

For US-89, the original remains in a private archive. The caller must display both versions, exclude competing writers and arrange separate owner authorization. A real override file, a changed guide or newer edits block the affected transition. Restoration uses the matching archive name and reactivates its original contents, including quarantined text. File tests cover a prior absence, an empty original, partial completion and stale restoration.

## G06

**Shared engineering principles.** Point two projects to one owner-maintained guide. Update that guide and observe the new text in fresh sessions for both projects, with unchanged checkouts.

**Enforcement.** Setup establishes the reference and the native client loads instructions. The owner maintains the guide. **Layers.** Fast, Integration, CI.

**Evidence and gap.** Two native sessions loading the revised guide remain unverified. A reference on disk alone establishes only its destination.

The library references one owner-maintained `ENGINEERING_PRINCIPLES.md` beside the global instructions. It verifies the guide again before application. Check actual discovery and read permissions separately in the client.

## G07

**Development identity.** Verify the human owner, distinct machine account and target repository independently by ID. Observe the authenticated actor on each actual operation, including Git transport and PR creation. Refuse a substituted actor, missing access or excessive authority.

**Enforcement.** Setup checks repository and actor IDs and effective permissions. GitHub authenticates the actor and enforces grants. **Layers.** Fast, Integration, CI, Hosted.

**Evidence and gap.** The [identity verifier](../src/identity.rs) reads the authenticated machine account and the repository through a caller-supplied machine session. It checks ordinary write access, then reads the open PR independently to match its author, repositories, branches and exact revision. Tests in `src/identity/tests.rs` substitute an owner session, omit fields and change the PR head.

On a shared OS login, the caller must pin the machine session and refuse missing credentials without a fallback. Check the Git transport separately. An API response cannot identify the account behind a Git push or demonstrate that another client cannot access owner credentials. Use disposable stand-ins to compare alternate clients inside and outside the sandbox.

## G08

**Ordinary startup and restart.** Start plain `codex` in the outer directory. Resume the same task with intact edits and hook trust. Open a different task and observe its distinct writable scope.

**Enforcement.** The native client loads session and task context. Its sandbox and active controls enforce writes. **Layers.** Integration, CI for automatable checks.

**Evidence and gap.** Authenticated native startup and restart with observed tool calls and resulting files remain unverified.

## G09

**Ordinary change.** Edit, test, commit, push, open a PR and update it. Match the tested revision to the remote branch, PR head, designated check and its source app after the update.

**Enforcement.** The client scopes edits, Git records commits, and GitHub enforces branch and PR access. The CI provider reports its check. **Layers.** Integration, CI, Hosted.

**Evidence and gap.** [Git integration](../tests/development.rs) exercises successive local pushes to a disposable remote. Native editing, hosted PR updates and their checks need separate observations.

## G10

**Worktrees and shared planning.** Read one instruction set and private plan from distinct checkouts. Observe a shared plan update while edits in one task stay outside the other task's files.

**Enforcement.** Project Setup wires shared resources, Git manages worktrees and the native sandbox enforces task write scope. **Layers.** Integration, CI.

**Evidence and gap.** Git integration checks shared layout and separate files. Native enforcement remains unverified. Checked saves that retain both concurrent contributions across interruption belong to M5.

## G11

**Denied operations.** Pair a permitted edit with prohibited system, dependency and network actions. Observe the specific refusal and unchanged resource for each, using harmless controls on applicable command and patch paths.

**Enforcement.** The native sandbox, approval policy and applicable protected guards enforce the active policy. Instructions describe intended use. **Layers.** Integration, CI for automatable checks.

**Evidence and gap.** Test the installed client separately from file publication. A broken tool, unreachable destination or client self-report cannot establish a policy denial.

The Linux library offers `guidance::profile::preview` and `preview_restore` for `config.toml`. Supply an absolute, private, owner-controlled `.codex` directory with mode 0700 and a nonempty engineering guide. Use individual regular files with mode 0600. Close other writers. Review the full proposal and its backup name before approving. Decline leaves files untouched. Repeat and compare bytes. To undo, supply the same checkout name and the original backup name. If the client added trust records or changed settings, keep both files and compare them privately before manually reconciling newer edits.

The proposed profile requests approval on demand, keeps an existing `never` policy, disables login shells, web search and sandbox networking, and requests no shell environment inheritance. It keeps recognized preference strings verbatim. Other layers, unknown settings and permission conflicts require separate review. The caller must trust every workspace root and verify the same named checkout is a direct directory without links in each. The profile allows reading the shared guide and outer instructions. It targets writes to that checkout with explicit exceptions for Git metadata and sensitive paths. Do not put secrets inside a checkout or rely on patterns to cover deeper folders or new files.

In a disposable workspace, compare a normal edit, a metadata write, reads of sample credentials and a loopback connection with and without the profile. Repeat after restart. Verify the shared guide is readable while an adjacent private file stays hidden. Test escalations, patch tools, dependency changes and other clients independently. This profile alone cannot isolate accounts on a shared OS login.

For US-51, an owner reviews a hook once and a developer resumes the same policy in a second task. The [hook verifier](../src/hook_review.rs) checks one synchronous command hook against a fresh native `hooks/list` reply for the requested directories. A trusted command path can still point to different executable contents. Check both the definition and the executable against the owner's reviewed bytes.

```mermaid
flowchart TD
    S([Start]) --> A[Owner reviews definition and guard]
    A --> B[Codex records native trust]
    B --> C[Request a fresh hook list for each task]
    C --> D{One trusted, enabled hook?}
    D -->|Yes| F{Definition and code match?}
    D -->|No| E([Stop and show mismatch])
    F -->|Yes| G[Verify allowed and denied tool calls]
    F -->|No| E
    G --> Z([Checks complete])
```

The caller supplies protected review data, stable files and the permitted task paths. The library compares the observations and checks execute permission for the current process. It cannot approve a hook or prevent a later change. Test a changed matcher, a disabled hook and a replaced executable separately. In an isolated client, allow an ordinary edit and deny a test manifest edit with both the shell and the patch tool. Check the resulting files after each session. A trusted status alone cannot establish enforcement.

## G12

**Standalone development.** Complete an independent fix in its own checkout and propose its tested head directly for protected review.

**Enforcement.** Git separates the checkout. GitHub controls topic access and protected review and merge. **Layers.** Integration, CI, Hosted.

**Evidence and gap.** Git integration checks branch isolation and local push. Native routing and a hosted standalone PR remain unverified.

## G13

**Milestone development.** Observe separate task branches and worktrees. Check each task PR head, checks and milestone ownership before integration, then open one integrated PR for the owner.

**Enforcement.** Git separates worktrees. The lead checks ownership and reviewed heads. GitHub enforces repository permissions and protected updates. **Layers.** Integration, CI, Hosted.

**Evidence and gap.** Git integration checks local topology and integration of the intended commit. Actual task PRs, client routing and owner review need hosted and native evidence.

## G14

**Protected changes.** Compare saved and effective rules and all exemptions. Only the named owner may update main, with no exemption from review or required CI. Missing actor lists leave this claim unverified. Verify blocked force pushes and deletion. On an authorized disposable target, exercise missing approval, failed CI and stale dismissal on a changed diff separately. With the required check passing from the approved app and one current non-author approval, verify the machine is denied specifically by the update restriction and the target stays unchanged. Observe the owner merge that same head through the ordinary UI without override.

**Enforcement.** GitHub applies effective branch rules and actor grants. The CI app reports the check, an eligible independent reviewer approves, and the owner performs the protected merge. **Layers.** Fast, CI, Hosted.

**Evidence and gap.** Golden tests compare saved and effective synthetic rules and reject spoofed CI. Independent controls and successful ordinary owner merge on a real disposable project remain unverified here.

## G15

**Retirement.** From outside the completed checkout, inspect registration, outstanding work and disposable outputs. Retire only the confirmed checkout. Check preserved work and evidence, remaining registrations and an idempotent second call.

**Enforcement.** The development workflow checks eligibility before asking Git to remove a worktree. Git and the filesystem expose remaining state. **Layers.** Fast, Integration, CI.

**Evidence and gap.** Git integration tests local removal, refusal for dirty work and stable readback. The guarded product operation and its second invocation remain unverified.

## G16

**Independent reproduction.** Provision each of two public synthetic projects from an empty start. For each project independently observe normal development, protected owner merge and zero-change setup without manual repairs.

**Enforcement.** Project Setup binds changes to one target. GitHub enforces each project's permissions. The acceptance reviewer verifies independently collected evidence for both projects. **Layers.** Fast, Integration, CI, Hosted.

**Evidence and gap.** Golden tests isolate two repository fixtures and reject crossed targets. Independent end-to-end hosted acceptance on both projects remains unverified.
