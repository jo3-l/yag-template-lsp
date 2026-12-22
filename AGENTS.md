# yag-template-lsp

Rust workspace for YAGPDB templates (a Go `text/template` variant), with a VS Code
extension in `editors/vscode/`.

## Verification

Before handing off a Rust change, run these and report any that could not be run:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo +nightly fmt --all --check  # rustfmt.toml needs nightly
```

After changing the extension, run `npm run compile` in `editors/vscode/`. It
type-checks, lints and bundles.

## Conventions

- Add a regression test when language behavior changes (parser, analysis, envdefs
  or formatter).
- Commit messages follow `scope: imperative summary`, for example
  `lsp: check for deprecated funcs`. Use `all` or `repo` for wide changes.
