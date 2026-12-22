# yag-template-format

## Formatter contract

- Return input that does not parse unchanged, with diagnostics.
- Output must parse, and formatting it again must not change it.
- Change only whitespace. Never change whitespace between non-whitespace
  characters of literal text.

## Layout rules

- Build documents from typed AST nodes, never by splitting source text. Only
  `pretty::render` decides line breaks, so rules must not measure widths.
- Newlines inside an action never affect its layout.
- Keep the spacing between actions and text on protected lines
  (`line_protection.rs`). On other lines, `block.rs` owns the spacing between
  actions; action and expression rules must not add separators or trim text.

## Snapshot tests

- Cover every formatting change in `tests/snapshots/`. Extend the fixture for the
  affected rule; add a new one only for a new rule or different options.
- Label groups of cases within a fixture with a template comment.
- Do not add fixtures for layouts that are only side effects of other rules. The
  corpus tests already check the contract on real templates.
- Update snapshots with
  `YAG_UPDATE_SNAPSHOTS=1 cargo test -p yag-template-format --test format_snapshots`,
  then review every `.out` diff.
