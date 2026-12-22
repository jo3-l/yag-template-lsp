# YAGPDB Template LSP

A VS Code extension providing rich editor support for YAGPDB's templating language.

**Recognized file extensions:** `.yag`, `.yagcc`, `.gotmpl`, `.go.tmpl`

## Features

Most basic LSP features are supported, notably:

- syntax highlighting
- live error reporting as you type
- code completion for variable and function names
- hover documentation for functions
- inlay hints for function parameter names
- document formatting

in addition to the following niceties:

- variable renaming
- goto definition for variables
- find all references for functions and variables
- automatic indentation
- folding ranges

More sophisticated type-aware code completion is on the roadmap as a long-term goal.

## Formatting

The extension includes a relatively sophisticated autoformatter. Either invoke VS Code's "Format Document" command manually,
or enable `editor.formatOnSave` for `.yag` files.

To tweak the formatter configuration, create a `yagfmt.toml` in your project folder. The following options are supported:

```toml
max_width = 100
indent = "tabs" # or a positive number of spaces
continuation_indent = "tabs" # or a positive number of spaces
delimiter_padding = "spaces" # or "none"
```

Formatting can be selectively disabled using comments: `{{/* fmt: skip */}}` turns off formatting for the next action only,
and `{{/* fmt: off */}}`, `{{/* fmt: on */}}` turns formatting on/off for entire regions of code.

## Custom function definitions

Definitions for YAGPDB's built-in template functions are bundled with the extension. To recognize additional functions,
point `yagTemplate.extraEnvdefFiles` at one or more `.ydef` files:

```jsonc
{
	"yagTemplate.extraEnvdefFiles": ["./defs/custom.ydef"],
}
```

Relative paths are resolved against the workspace root.
