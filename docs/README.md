# Read the AEGIS handbook

Start with the [illustrated journeys](journeys.md) to follow a change from project creation to owner review. The [architecture](architecture.md) shows which parts of the system make each decision. The [verification guide](verification.md) explains what would establish that each protection works.

## Build an offline copy

The Markdown files and their Mermaid diagrams are the source of truth. After acquiring the locked dependencies, run this command from the checkout with an existing private output directory outside the repository.

```sh
cargo run --locked --offline --bin handbook -- docs "$HOME/AEGIS-handbook.html"
```

Open the resulting file in a browser. Expand a chapter in the contents to navigate by topic. Each flowchart becomes a list of labeled connections and each sequence becomes an ordered exchange. Expand **Mermaid source** below an illustration to see its editable form. The edition uses no network resources. Rust source references are paths relative to the checkout.

Use an unused filename or an earlier generated edition. Regenerating an edition replaces any manual changes to the HTML. Keep edits in the Markdown sources and use one writer per output path. Running again with unchanged content preserves the file. The generator checks links between chapters and reports unsupported diagram types. Run `cargo test --locked --offline --bin handbook` after changing a chapter.
