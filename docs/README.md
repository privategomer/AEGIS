# Read the AEGIS handbook

Start with the [illustrated journeys](journeys.md) to follow a change from project creation to owner review. The [architecture](architecture.md) shows which parts of the system make each decision. The [verification guide](verification.md) explains what would establish that each protection works.

## Build an offline copy

The Markdown files and their Mermaid diagrams are the source of truth. After acquiring the locked dependencies, run this command from the checkout with an existing private output directory outside the repository.

```sh
cargo run --locked --offline --bin handbook -- docs "$HOME/AEGIS-handbook.html"
```

Open the resulting file in a browser. Expand a chapter in the contents to navigate by topic. Each illustration is an inline SVG. Use **Enlarge** and scroll the drawing to inspect details, or **Fit to width** to see the whole view. The size control works with Tab and Space. Focus the drawing to scroll with the arrow keys. **Text description** gives an equivalent reading order. **Mermaid source** shows the editable definition. The edition uses no network resources. Rust source references are paths relative to the checkout.

Use an unused filename or an earlier generated edition. Regenerating an edition replaces any manual changes to the HTML. Keep edits in the Markdown sources and use one writer per output path. Running again with unchanged content preserves the file. The generator checks links between chapters and reports unsupported diagram types. Run `cargo test --locked --offline --bin handbook` after changing a chapter.

## Explain the change visually

Before a milestone begins, show the current user journey, the proposed change within its system boundary and the expected journey afterward. Use the same example, actors and orientation across the views. Show the commands a person runs alongside the identity, permissions and resources involved. Call out what stays the same. At completion, show those views again with observed outcomes, evidence and explicit gaps. Keep proposed and demonstrated behavior distinguishable in the picture itself. Keep private project records separate from the generic examples here.

## Choose and check an illustration

Start with the question a reader should be able to answer. Give each diagram its own heading and explain the scope, especially when a view describes a target instead of implemented behavior. Keep one editable source and a text equivalent. A list can describe a diagram but cannot stand in for its geometry.

| Reader's question | Form | Check in the rendered edition |
| --- | --- | --- |
| Who uses the system and what crosses its boundary? | System context | Show each person and system once, with named, directed relationships. Keep internal modules out of this view |
| What runs, stores data or calls another part? | Container or component diagram | Pick one level of detail. Distinguish processes, stores and external systems, or show dependencies within one container. Explain arrow direction |
| Where does it run and who can change it? | Deployment or trust map | Place resources inside the correct boundary. Trace local and hosted authority separately |
| How does a task proceed? | Flowchart | Trace a rounded start through action boxes and decision diamonds to explicit outcomes. Label each branch and follow retries and joins. Include only choices that actually occur |
| Who calls whom and when? | Sequence diagram | Give participants columns and vertical lifelines. Read messages downward in order. Follow the arrowhead to the receiver, dashed replies back to the caller and alternative paths inside their frames |
| How do values or states change? | Chart, timeline or state diagram as appropriate | Identify units, scale, order, transitions and any missing observations. Explain encodings and avoid relying on color alone |

Check the **built file** offline at a wide and a narrow viewport. Read each diagram at full size. Trace at least one complete path and every alternative against the source. Check arrowheads, intersections, order, legible labels, contrast, clipping and boundaries. Check the size control, keyboard access, text description and source. Preserve the same meaning in print. Test a broken example such as a missing arrow or reversed reply. Passing syntax checks alone cannot establish that a reader sees the intended diagram.

## Authoring for the offline renderer

The Rust builder supports a small Mermaid subset for these chapters. It reports unsupported diagrams during the build. Extend the renderer and its tests together before using a new form.

- For structure, use the existing `flowchart LR` or `flowchart TB` maps. Define nodes once as `A["Name"]`, reference their IDs and use `A -->|Relationship| B` for arrows. The deployment and trust views each use one `subgraph`. The [map layouts](../src/bin/handbook/handbook_diagram/maps.rs) associate each heading and node ID with a position and role. Review placement and bends when changing a map
- For a process, use `flowchart TD`, a single `S([Start])`, actions such as `A[Inspect]`, questions such as `B{Ready?}` and named outcomes such as `Z([Saved])`. Write one connection per line. The first labeled outcome of each decision continues down the main path. The second can finish, rejoin or return to a previous step. Keep decisions on the main path
- For a sequence, use `sequenceDiagram` and declare columns with `participant A as Name` before the first call. Use `A->>B: Request` and `B-->>A: Reply` between distinct participants. Use `Note over A,B: Explanation` for context and `alt`, `else` and `end` for alternatives without nesting

### Paired user journeys

In the [journey chapter](journeys.md), keep one person's task and the same actors across both perspectives. Start with the illustrated before and after. Expand **Developer view** to trace the message that explains the change. Each sequence has an independent size control, text description and editable Mermaid source. A scenario label identifies a risk or target. Keep actual observations, software revisions and reviewed HTML snapshots in the project's private evidence.

Under one second-level journey heading, write a third-level heading for each side in the form `### Before | Headline | Evidence status` followed by its `After` counterpart. For each side, provide a `**Path**` line with six short labels separated by spaced vertical bars. They name the person's action, the tool's action, the turning point, the person's response and two lines describing the outcome. Use four or five sequence participants in the same order on both sides. The first is the person and the second is the tool or agent. A fifth column denotes the independent reviewer. Place the Mermaid comment `%% turn` immediately before the decisive exchange. End with a note spanning the first and last participants. Check that the person, turning point and outcome match in the illustration, transcript and sequence.

### Glossary links

Define each term under a second-level heading in the [glossary](glossary.md), followed by one plain-text definition on a single source line. Use a Markdown link such as `[worktree](glossary.md#worktree)` at the point of use. In the offline edition, hovering or focusing that link reveals its definition beside the term. Clicking or pressing Enter opens the glossary entry. A screen reader can read the definition as the link's description.
