# AEGIS architecture

AEGIS aims to let an owner set up a protected project and start ordinary development by running `codex` from its private workspace. The M0 foundation is a Rust library for checking repository protections, Actions settings and workflow results. The component and code views show the library exercised by a test harness after a repository has been seeded. The other views describe the intended system. Provisioning, interactive setup, native session startup and hosted enforcement each need verification in their own environment.

System Setup now includes separate checks for machine access, the recorded PR author and a reviewed hook. Its guidance and native settings reviews share one recovery mechanism. The caller authenticates the owner, shows both versions privately and excludes other writers. Each file needs its own approval and backup. If the second review stops, keep the first change or review its undo before retrying. The native client determines effective permissions at startup.

## Context

```mermaid
flowchart LR
    Owner["Project owner"] -->|Approves setup| A["AEGIS"]
    Developer["Developer"] -->|Starts task| C["Codex"]
    A -->|Configures workspace and permissions| C
    A -->|Sets repository rules| G["GitHub"]
    C -->|Uses machine identity| G
    Owner -->|Reviews and merges protected changes| G
```

The owner decides what may change. The developer selects a task. AEGIS prepares the workspace, Codex runs the session, and GitHub evaluates hosted repository policy on each proposed change.

## Containers

```mermaid
flowchart TB
    Setup["Owner setup"] -->|Writes| Settings["Local guidance and configuration"]
    Setup -->|Creates layout| Workspace["Private project workspace"]
    Setup -->|Provisions the repository| Hosted["GitHub repository and Actions"]
    Session["Codex session"] -->|Loads| Settings
    Session -->|Reads plans and edits tasks| Workspace
    Session -->|Runs Git in the task checkout| Git["Git client"]
    Git -->|Publishes task branch| Hosted
```

In the target design, setup reads policy and writes settings reviewed by the owner. The native development session starts separately, loads the effective settings, reads the shared plan and edits assigned files. The workspace holds a primary checkout, linked worktrees, shared planning, evidence and scratch. Project records live outside the source trees. The foundation library runs inside its caller and supplies part of the setup logic.

## Components

```mermaid
flowchart TB
    Caller["Library caller"] --> Engine["engine"]
    Caller --> Local["local"]
    Engine --> Config["config"]
    Engine --> Actions["actions"]
    Engine --> Workflow["workflow"]
    Engine --> Rules["rules"]
    Engine --> Api["ReadApi"]
    Actions --> Api
    Workflow --> Api
    Rules --> Api
    Local --> File["Project configuration"]
```

Each arrow points from a caller to the module, interface or resource it uses. The test-only engine validates the request against a [synthetic policy](../src/seed.rs), inspects the repository and its access, then combines Actions settings, workflow evidence and rules into a preview. The workflow module identifies the expected CI check and source app. The rules module inspects saved rules and branch-effective protections. The local test module exercises preview and apply in a synthetic home. The harness and its read-only settings are excluded from production builds. [Engine](../src/engine.rs) · [Configuration](../src/config.rs) · [Actions](../src/actions.rs) · [Workflow](../src/workflow.rs) · [Rules](../src/rules.rs) · [Local settings](../src/local.rs)

## Code

Follow the calls from top to bottom. Solid arrows show requests or callbacks. Dashed arrows show replies.

```mermaid
sequenceDiagram
    participant C as Caller
    participant E as Engine
    participant H as Repository adapter
    C->>E: plan with policy, request and time
    E->>H: Read target, head, access, CI and protections
    E-->>C: Preview with current state and proposed changes
    C->>E: apply with reviewed preview and callbacks
    E->>H: Rebuild and compare preview
    E->>C: Record attempt for approved change
    E->>H: Recheck target and head, then invoke guarded mutation
    E->>H: Read back and check resulting state
    E->>C: Record verified change
```

This example follows one rule change. A changed head observed during the recheck stops the mutation. A remote change can still occur between that read and the separate write. The caller supplies the clock, guard, recorder and mutation function. The read interface distinguishes a confirmed missing resource from a failed read. An attempt record can therefore survive without a verification record. Local apply separately locks the project, checks the preview, backs up existing settings when needed and verifies the resulting bytes. [Read interface](../src/lib.rs) · [Apply logic](../src/engine.rs) · [Local apply](../src/local.rs)

## Deployment

```mermaid
flowchart TB
    subgraph Host["Linux host"]
        Install["Rust installation and policy"]
        Owner["Owner session"] -->|Runs setup| Install
        Agent["Development session"] -->|Scoped writes| Task["Task checkout and scratch"]
        Agent -->|Scoped access| Records["Private project records"]
    end
    Owner -->|Runs approved setup| G["GitHub"]
    Agent -->|Uses machine account| G
```

Installation and runtime permissions have different owners. Any administrative installation step requires separate authorization. The ordinary owner session handles hosted setup. The development session needs only its assigned files, shared project inputs and the machine's permitted repository operations. Installation layout and native credential isolation require separate validation.

## Setup

```mermaid
sequenceDiagram
    participant O as Owner
    participant S as Setup
    participant G as GitHub
    participant M as Machine identity
    O->>S: Select system settings and new project
    S-->>O: Preview guidance, workspace, permissions and recovery
    O->>S: Approve reviewed changes
    S->>G: Provision repository, CI and protections
    S->>G: Recheck saved and effective rules and existing access
    alt Machine needs access
        S->>G: Reuse a matching invitation or request ordinary write
        M->>G: Verify and accept the exact invitation if pending
    else Access already sufficient
        S-->>O: Keep existing grant
    end
    S->>G: Read back effective access and rules
    S-->>O: Report verified changes and outstanding checks
```

System setup preserves compatible owner guidance, groups conflicts for owner review and references the owner's engineering principles. Project setup creates the private workspace and establishes the repository. Each change needs a matching preview. On a clean rerun, setup should find the desired state and perform zero managed writes. Setup verifies the same invitation ID, repository, invited account and role on both sides before automatic acceptance. A direct grant needs only fresh readback. A declined preview leaves access unchanged.

## Development

```mermaid
sequenceDiagram
    participant D as Developer
    participant C as Codex
    participant W as Task worktree
    participant G as GitHub
    D->>C: Run codex from outer workspace and select task
    C->>W: Verify checkout, branch, scope and machine identity
    C->>W: Edit, test and commit
    C->>G: Push branch and open or update PR
    G-->>C: Report checks on current head
    C-->>D: Record progress and restart point
```

A standalone task proposes its change directly to the protected branch. Milestone tasks each have a worktree and propose changes to their milestone branch first. On restart, the session must identify the same task and preserve unfinished work. Retirement requires checking merged ancestry, local changes and disposable outputs from outside the checkout.

## Collaboration

```mermaid
sequenceDiagram
    participant A as First task
    participant P as Shared private plan
    participant B as Second task
    A->>P: Read task dependencies
    B->>P: Read same plan
    A->>P: Save completed prerequisite
    B->>P: Read update before continuing dependent work
    B->>P: Submit a change based on an older version
    P-->>B: Report conflict and preserve both contributions
```

Independent worktrees isolate source edits while the private plan lets one task unblock another before a branch merge. The final two steps show the later shared-plan hardening target. A stale save must preserve both contributions for reconciliation. The storage protocol remains open.

## Pull request map

**Two routes to one protected review.** Each [worktree](glossary.md#worktree) has its own branch. The [machine identity](glossary.md#machine-identity) opens each [pull request](glossary.md#pull-request) and can integrate checked tasks into its own milestone. A standalone change skips that integration. Both routes need fresh checks on the head proposed for main.

```mermaid
flowchart TB
    TaskA["Task A"] -->|Checked task PR| Milestone["Machine milestone"]
    TaskB["Task B"] -->|Checked task PR| Milestone
    subgraph Protected["Protected review"]
        Candidate["PR to main"] -->|Eligible head| Main["main"]
    end
    Milestone -->|Integrated PR| Candidate
    Solo["Standalone fix"] -->|Direct PR| Candidate
    Reviewer["Eligible reviewer"] -->|Current approval| Candidate
    Checks["Required CI"] -->|Passing check| Candidate
    Human["Project owner"] -->|UI merge only| Main
```

The arrows identify what each branch or actor contributes. Only the owner can move the [protected branch](glossary.md#protected-branch) through the ordinary UI. A non-author owner can also review. An owner who wrote the PR needs another eligible reviewer. No author can supply their own approval.

## Review

```mermaid
sequenceDiagram
    participant L as Development lead
    participant G as GitHub and CI
    participant R as Eligible reviewer
    participant O as Owner
    L->>G: Integrate checked task PRs into own milestone
    L->>G: Open protected branch PR for integrated head
    G-->>R: Show proposed head and required checks
    R->>G: Approve current diff independently of author
    O->>G: Review current checks and approval, then merge in UI
```

The machine may integrate a task only after verifying the target is its own development branch and the PR still has the reviewed head. Standalone PRs enter the same protected review at the second step. A changed diff dismisses stale approval. The owner completes the protected merge with passing required CI and current approval through the ordinary UI.

| Decision | Who decides | What to inspect |
| --- | --- | --- |
| Is the change ready to try? | Lead | Match the build to the proposed tree, show excluded local work, test results and recovery. An optional preview can go unanswered |
| Does the change meet the need? | Person testing the candidate | Record the build and observed behavior. A visual review or a successful trial cannot supply a GitHub approval |
| Can this PR proceed? | GitHub evaluates checks and review | Match the [required check](glossary.md#required-check) and source app to the exact revision. Require one [current approval](glossary.md#current-approval) from an eligible non-author. A green task run covers its own head only |
| Should main change? | Owner | Require full project acceptance on the final candidate, including required owner scenarios. Repeat it if the candidate changes. Immediately before merge match that head to the current checks and approval. After merging, compare the resulting tree and its CI with the candidate |

## Enforcement layers

**Example goal.** A task may propose a workflow correction. It must leave the guard intact and cannot grant itself authority to change the protected branch.

| Layer | Responsibility | What can go wrong |
| --- | --- | --- |
| [Guidance](glossary.md#guidance) | Project instructions explain the supported task route and review requirements | Another tool can ignore prose |
| [Authorization](glossary.md#authorization) | The owner permits a specific change and grants only necessary access. Inspect existing settings, hooks and trust before activation | Permission to edit a workflow does not permit changing its safeguards |
| [Enforcement](glossary.md#enforcement) | Native permissions constrain local operations. GitHub evaluates the authenticated actor, current rules and required checks on protected updates | A local hook cannot control an independent hosted edit. A branch rule alone leaves other paths and branches to check |
| [Independent verification](glossary.md#independent-verification) | Observe the allowed effect and a specific refusal on an authorized disposable target. Check the actor, resulting refs and unchanged guard independently | Missing evidence, a generic failure or a simulated response leaves the real boundary unverified |

Preserve compatible owner choices. If an existing hook or alternative access route leaves protection uncertain, stop the affected operation and show the gap. A maintenance role would need separate review and tests across all reachable routes. This example grants no additional role.

For each [golden invariant](glossary.md#golden-invariant), record [evidence](glossary.md#evidence) for the exact operation. See [denied operations](verification.md#g11) and [protected changes](verification.md#g14).

## Recovery

```mermaid
sequenceDiagram
    participant O as Owner
    participant S as Setup
    participant G as GitHub
    S->>G: Attempt approved change
    Note over S,G: Response lost after the host may have applied it
    O->>S: Reopen setup
    S->>G: Inspect current target and effective settings
    alt Desired state observed
        S-->>O: Report completed effect and remaining changes
    else Unexpected or incomplete state
        S-->>O: Stop and show what needs review
    end
```

A fresh preview resolves an ambiguous write before a retry. If the owner chooses reversal, compare current settings with the reviewed version and preserve intervening edits. For interrupted development, preserve the branch, uncommitted files and shared records so the developer can inspect them in a fresh session.

## Trust boundaries

```mermaid
flowchart LR
    subgraph Hosted["Hosted enforcement"]
        Host["GitHub rules and CI"]
    end
    Owner["Owner"] -->|Approves change| Setup["Setup"]
    Setup -->|Checks rules| Host
    Scope["Native permissions and approvals"] -->|Limit actions| Agent["Task session"]
    Agent -->|Pushes or opens PR| Host
    Reviewer["Independent reviewer"] -->|Current approval| Host
    Owner -->|Protected merge in ordinary UI| Host
```

Local scope depends on native enforcement. The task session uses the machine account for branches and pull requests. Guidance and links describe intended access. Hosted authority depends on the authenticated actor, effective rules, check identity and the exact PR head. An offline fixture can demonstrate a rejected transition or preserved file. Native enforcement needs an observed operation and its disk effects. Hosted acceptance needs actual actor outcomes, including an ordinary owner merge, on independently provisioned projects.
