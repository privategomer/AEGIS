# User journeys

An owner wants a new project where a developer can open an ordinary terminal, type `codex`, and propose a change for review. Story IDs identify the part of each goal illustrated here. These journeys follow that change from the owner's first setup decision to the retirement of the last task checkout. The diagrams show the intended experience. Each story names an observable acceptance check. A Rust source link identifies a narrower foundation check where one exists. A golden check link names the verification goal and its documented status.

## Establish a baseline and set up the system

At M0 the developer tries the ordinary entry point from a disposable outer project directory. The full development check later requires observing an edit and its boundaries after restart. At M1 the owner wants the same guidance in the next project and wants to keep personal additions when setup changes it.

```mermaid
flowchart TD
    S([Start]) --> A[Preview guidance and permissions]
    A --> B{All edits compatible?}
    B -->|Yes| C[Keep recognized edits below the managed section]
    B -->|No| D[Preserve the original and group conflicts for owner review]
    C --> E[Owner reviews the changes and how to undo them]
    D --> E
    E --> F{Inputs still match?}
    F -->|Yes| G[Apply and verify in a fresh session]
    F -->|No| A
    G --> H[Run setup again]
    H --> Z([No changes needed])
```

| Story | User, motivation and outcome | Acceptance | Foundation or remaining work |
| --- | --- | --- | --- |
| US-04 | An owner maintains guidance once so new projects use the same engineering principles | Preview, preserve a safe edit, quarantine a conflict for review, apply, reopen Codex and undo. Repeating adds no duplicate | [Setup](architecture.md#setup). Global instruction merging and client verification remain targets. [Preservation](verification.md#g04), [quarantine](verification.md#g05), [shared principles](verification.md#g06) |
| US-08 | An owner needs to judge the cost of a change before authorizing it | Review the proposed changes and how to undo them. A changed input requires a new preview | [Components](architecture.md#components). The [local settings tests](../src/local.rs) reject stale previews. Human-readable preview and undo remain targets |
| US-35 | A developer wants everyday project work to use the machine identity while the owner retains administrative access | Verify the machine login. An unavailable machine login stops the operation without switching to the owner | [Trust boundaries](architecture.md#trust-boundaries). Session and credential isolation need a native integration check |
| US-93 | An owner reuses a dedicated development account so a first contribution has a known, limited role | Verify account identity and effective permissions before the contribution and compare the personal account before and after setup | [Context](architecture.md#context). The [policy tests](../src/seed.rs) require distinct actors. Live identity and permission checks remain targets |
| US-89 | An owner needs to reverse a setup change without losing personal work | Reverse a reviewed change and compare with the original settings. A newer edit must survive a stale reversal | [Recovery](architecture.md#recovery). The [local backup tests](../src/local.rs) check matching backup bytes during retry. Reversal remains a target |

## Create the first project

At M2 the owner starts with an empty private workspace. Source goes into the checkout. Plans, evidence and scratch have separate homes outside Git. Project Setup shows the owner the repository, both identities, CI, protections and proposed access. This preview changes nothing. The owner can decline. After approval, setup checks for drift and handles the invitation without asking the owner to switch accounts.

```mermaid
flowchart TD
    S([Start]) --> A[Check accounts, protections and current access]
    A --> P{Accounts and scope valid?}
    P -->|Yes| B{Ordinary write already granted?}
    P -->|No| Q([Stop for access review])
    B -->|No| C[Owner reviews the proposed grant]
    B -->|Yes| V[Verify access and effective rules]
    C --> D{Owner approves?}
    D -->|Yes| E{Inputs still match?}
    D -->|No| X([Keep current access])
    E -->|Yes| F[Reuse a matching invitation or request ordinary write]
    E -->|No| Y([Stop and show changes])
    F --> G{Invitation pending?}
    G -->|Yes| H[Machine verifies and accepts the exact invitation]
    G -->|No, direct grant| V
    H --> V
    V --> J[Repeat setup and check for writes]
    J --> K{Rules valid and no writes needed?}
    K -->|Yes| Z([Access verified])
    K -->|No| R([Stop and investigate])
```

An unexpected account, invitation or effective permission stops onboarding before the first contribution. If setup loses a response, it reads both accounts again before retrying. A completed setup checks the existing grant without asking for another approval.

| Story | User, motivation and outcome | Acceptance | Foundation or remaining work |
| --- | --- | --- | --- |
| US-41 | A project owner wants the first task to start inside known boundaries | From an empty workspace, locate source and private planning, inspect what the task may write, then repeat setup and observe zero changes | [Setup](architecture.md#setup). The [local apply tests](../src/local.rs) verify a second settings apply preserves the file. Complete workspace creation remains a target. [Clean setup](verification.md#g01), [zero-change repeat](verification.md#g02) |
| US-43 | A maintainer wants an agent to contribute while protected updates stay under review | Check a read-only preview and a declined grant. Approve access, interrupt after an invitation, resume without duplicating it and verify a task push succeeds while a direct protected update is denied | [Trust boundaries](architecture.md#trust-boundaries). The [rules tests](../src/rules.rs) compare effective rule parameters and the [access tests](../src/engine.rs) reject elevated access. Hosted actor trials remain open |
| US-97 | A reviewer needs to know who actually acted before trusting a contribution | Compare the requested account with the service's recorded actor. Flag missing evidence or a mismatch | [Code](architecture.md#code). The [access fixtures](../src/engine.rs) check account identity during setup. Action attribution on the service remains a target. [Machine identity](verification.md#g07) |
| US-16 | A lead wants a single offline plan and control over what collaborators see in Git | Save a decision, reopen it offline and follow its links. Check that shared plans and evidence stay outside Git | [Containers](architecture.md#containers). Private planning layout and selective publication need filesystem and Git checks. [Shared planning](verification.md#g10) |

## Develop and restart

At M3 a maintainer can send one standalone fix for review or divide a milestone across task checkouts. The developer needs to pick up where they left off even if another contributor has pushed or a previous session stopped halfway through.

```mermaid
flowchart TD
    S([Start]) --> A[Open codex in the outer workspace]
    A --> B{Which assignment?}
    B -->|Standalone| C[Edit and test in the assigned checkout]
    B -->|Milestone| D[Lead assigns a separate checkout to each task]
    D --> C
    C --> E[Commit and update the task PR]
    E --> F{Head matches review?}
    F -->|Yes| G([Ready for CI and review])
    F -->|No or unknown| H[Preserve edits and inspect the change]
    H --> I[Reconcile with the contributor before resuming]
    I --> J([Ready to resume])
```

| Story | User, motivation and outcome | Acceptance | Foundation or remaining work |
| --- | --- | --- | --- |
| US-10 | A developer wants to start and resume work without custom launch commands | Run `codex` from the outer directory twice. Check that a resumed task has the original branch, checkout and pending edits | [Development](architecture.md#development). Native routing and restart need an observed session. [Launch and restart](verification.md#g08) |
| US-13 | A developer needs an authorized commit to survive restart so a fix can progress to review | Commit, restart at the reviewed revision and verify pending edits. Move the head unexpectedly and exercise recovery. Keep operations within approved access | [Development](architecture.md#development). Git handoff and restart remain targets. [PR update](verification.md#g09), [standalone task](verification.md#g12) |
| US-48 | A lead assigns parallel work so each contributor edits the right checkout | Assign two tasks. After restart, recover each milestone, assignee, branch and checkout. A mismatched checkout stops edits | [Collaboration](architecture.md#collaboration). Assignment and restart checks remain targets. [Milestone tasks](verification.md#g13) |
| US-99 | A developer needs to synchronize committed changes without discarding pending work | Fetch a changed task branch, keep unfinished edits and recheck the PR head and CI after synchronization | [Collaboration](architecture.md#collaboration). Synchronization and conflict handling need disposable Git repositories |
| US-87 | A developer returning after a crash wants the task to resume at the first unfinished action | Interrupt after a completed action. Observe actual state, reconcile pending work and resume without duplicating the action | [Recovery](architecture.md#recovery). The [Actions tests](../src/actions.rs) cover observation after a lost response. Ordinary task recovery remains a target. [Interrupted recovery](verification.md#g03) |
| US-31 | An owner authorizes a project build while retaining control over machine-wide changes | Let the build request a system install and a settings change. Verify the build's authorized effects and that both additional effects are absent | [Deployment](architecture.md#deployment). Native enforcement needs a disposable system check. [Denied operations](verification.md#g11) |
| US-32 | A developer needs approved project networking while unrelated requests remain blocked | Verify the approved project operation and check a denied request using controlled destinations | [Trust boundaries](architecture.md#trust-boundaries). Data and destination enforcement need a controlled integration check |
| US-51 | A developer needs changes to dependencies to stay within the approved scope | Attempt an unauthorized dependency change. Check the denial and confirm that the manifest, lockfile and installed packages are unchanged | [Deployment](architecture.md#deployment). Enforcement remains an integration target |

## Review, retire and repeat

A reviewer needs to know exactly which revision passed. For a standalone fix, the protected pull request goes to the owner. For a milestone, the machine can merge checked task PRs into its own milestone branch, then propose the combined change. At M4 the owner exercises the whole journey on two independently provisioned public synthetic projects. Each must support normal development, a protected owner merge and a zero-change setup rerun. A failed second project leaves independent reproduction open. [Independent project](verification.md#g16)

```mermaid
flowchart TD
    S([Start]) --> A[Machine updates the PR with reviewed files]
    A --> B{CI passed and approval current?}
    B -->|Yes| D[Owner merges through the protected branch UI]
    B -->|No| C[Fix the change or seek fresh review]
    C --> A
    D --> E[Lead inspects each checkout from outside it]
    E --> F{Safe to retire?}
    F -->|Yes| G[Remove the merged checkout and measure space reclaimed]
    F -->|No| H[Keep the checkout and identify unfinished work]
    G --> X([Checkout retired])
    H --> Y([Work preserved])
```

| Story | User, motivation and outcome | Acceptance | Foundation or remaining work |
| --- | --- | --- | --- |
| US-59 | A reviewer needs criterion-level results to decide what still needs testing | Distinguish verified, failed and unverified results for the current revision. An earlier passing run leaves a changed revision unverified | [Review](architecture.md#review). The [workflow tests](../src/workflow.rs) distinguish pending and failed runs and check revisions. Criterion-level reporting remains a target |
| US-60 | An owner needs new commits to trigger review of the actual proposed head | Update the existing PR as the machine. Exercise failed CI and stale approval. Verify only the owner can merge the current approved, passing head through the UI without override | [Review](architecture.md#review). [Workflow](../src/workflow.rs) and [rules](../src/rules.rs) fixtures cover run evidence and rulesets. Hosted merge authority remains to be demonstrated. [Protected merge](verification.md#g14) |
| US-63 | A contributor checks outgoing files and commit attribution to keep private material out of public changes | Review proposed contents and commit metadata. Exclude synthetic private notes and personal attribution before publishing | [Trust boundaries](architecture.md#trust-boundaries). The development lead reviews the outgoing diff and Git metadata |
| US-66 | A lead wants to recover storage when a milestone closes and keep unfinished work recoverable | Close one merged checkout and retain one with unmerged work. Verify the retained edits, removed checkout and measured space reclaimed | [Recovery](architecture.md#recovery). Guarded retirement remains an integration target. [Retirement](verification.md#g15) |

## Harden shared saves

At M5 two contributors reopen the same private plan in the retained project. The first saves a change while the second still has the earlier version open. The second needs to see both contributions before choosing how to combine them.

```mermaid
flowchart TD
    S([Start]) --> A[Two contributors open the same plan]
    A --> B[First contributor saves]
    B --> C[Second submits an edit based on the old version]
    C --> D[Keep the current plan and pending contribution]
    D --> E{Session interrupted?}
    E -->|No| G[Review both changes together]
    E -->|Yes| F[Reopen and recover both contributions]
    F --> G
    G --> H[Save the reviewed result against the current version]
    H --> Z([Both changes saved])
```

| Story | User, motivation and outcome | Acceptance | Foundation or remaining work |
| --- | --- | --- | --- |
| US-12 | Two contributors sharing a plan need each person's edits to survive concurrent work | Attempt a stale save, interrupt reconciliation, restart and verify both contributions remain recoverable. Save the reviewed plan and repeat the earlier project checks after upgrade | [Collaboration](architecture.md#collaboration). Checked plan saves remain a target. The [local settings tests](../src/local.rs) exercise concurrent settings writes only. [Shared planning](verification.md#g10) |
