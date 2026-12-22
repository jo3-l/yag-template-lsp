# yag-template-format

## Formatter contract

- Return input that does not parse unchanged, with diagnostics.
- Output must parse, and formatting it again must not change it.
- Change only whitespace. Never change whitespace between non-whitespace
  characters of literal text.

## Layout rules

- Build documents from typed AST nodes, never by splitting source text. Only
  `pretty::render` decides line breaks, so rules must not measure widths.
- Newlines inside an action affect its layout only through
  `Formatter::is_expanded`, which keeps a call's arguments on separate rows if
  they were written that way.
- `max_width` is a target. Content that is too short to deserve its own row may
  go past it by `TOLERATED_OVERFLOW`, and closing delimiters are not counted.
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
