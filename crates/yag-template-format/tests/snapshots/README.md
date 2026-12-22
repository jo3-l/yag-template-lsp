# Formatter snapshots

Each `.in` file is a complete formatter input, and its sibling `.out` file is
the exact formatter output. An input may begin with front matter that sets
formatter options, written like a `yagfmt.toml` file:

```
---
max_width = 30
continuation_indent = 2
---
{{ print .First .Second }}
```

Omitted options use the formatter defaults.

Run

```
YAG_UPDATE_SNAPSHOTS=1 cargo test -p yag-template-format --test format_snapshots
```

to create or update snapshots. Ordinary test runs never modify them.
