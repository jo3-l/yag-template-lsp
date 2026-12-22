//! Function-call layout rules.
//!
//! A call has one of these layouts:
//!
//! - **One line**, if it fits.
//!
//! - **Key/value rows**, if its variadic parameter is named `opts` or
//!   `keyvalues`. Fixed arguments stay beside the callee.
//!
//!   ```text
//!   {{ sdict
//!       "name" "Ada"
//!       "score" 42
//!   }}
//!   ```
//!
//! - **Argument rows**, if it has several variadic arguments and all of them are
//!   parenthesized. Fixed arguments stay beside the callee.
//!
//!   ```text
//!   {{ parseArgs 1 "Usage: ..."
//!       (carg "string" "name")
//!       (carg "int" "amount")
//!   }}
//!   ```
//!
//! - **Hugged last argument**, if that argument is a parenthesized call and is
//!   not one of several variadic arguments. It opens on the row of the outer call.
//!
//!   ```text
//!   {{ sendMessage nil (cembed
//!       "title" "..."
//!       "description" "..."
//!   ) }}
//!   ```
//!
//! - **Wrapped arguments**, for any other call. They wrap like words in a
//!   paragraph, unless one of them is itself too long for a row. Then the call
//!   uses argument rows.
//!
//!   ```text
//!   {{ print "first" "second" "third"
//!       "fourth" }}
//!   ```
//!
//! A call that is written with its arguments on separate rows keeps them there,
//! even if it would fit on one line. See [`Formatter::is_expanded`].

use yag_template_envdefs::EnvDefs;
use yag_template_syntax::ast::{AstNode, Expr, ExprCall, FuncCall};

use crate::lower::Formatter;
use crate::pretty::{Doc, Fill, LastItem, concat, empty, force_break, group, soft_break, soft_line, space, text};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum CallLayout {
    Default,
    Variadic {
        fixed_count: usize,
        row_style: VariadicRowStyle,
    },
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum VariadicRowStyle {
    Arguments,
    KeyValuePairs,
}

impl CallLayout {
    /// How many arguments stay beside the callee when the others get rows.
    fn fixed_count(self) -> usize {
        match self {
            Self::Default => 0,
            Self::Variadic { fixed_count, .. } => fixed_count,
        }
    }

    /// Whether the call always puts its arguments on separate rows when it breaks.
    fn has_rows(self, args: &[Expr]) -> bool {
        match self {
            Self::Default => false,
            Self::Variadic {
                row_style: VariadicRowStyle::KeyValuePairs,
                ..
            } => true,
            Self::Variadic { fixed_count, .. } => {
                let variadic = &args[fixed_count..];
                variadic.len() > 1 && variadic.iter().all(|arg| matches!(arg, Expr::Parenthesized(_)))
            }
        }
    }
}

fn classify_call(envdefs: &EnvDefs, name: &str, actual_count: usize) -> CallLayout {
    let Some(function) = envdefs.funcs.get(name) else {
        return CallLayout::Default;
    };
    let Some(variadic) = function.params.last().filter(|param| param.is_variadic) else {
        return CallLayout::Default;
    };

    let fixed_count = function.params.len() - 1;
    if actual_count <= fixed_count {
        return CallLayout::Default;
    }

    let row_style = match variadic.name.as_str() {
        "opts" | "keyvalues" => VariadicRowStyle::KeyValuePairs,
        _ => VariadicRowStyle::Arguments,
    };
    CallLayout::Variadic { fixed_count, row_style }
}

impl Formatter<'_> {
    pub(super) fn func_call(&self, expr: FuncCall) -> Option<Doc> {
        let name = expr.func_name()?;
        let args = expr.args().collect::<Vec<_>>();
        let layout = classify_call(self.envdefs, name.get(), args.len());
        self.call(text(name.get()), &args, layout)
    }

    pub(super) fn expr_call(&self, expr: ExprCall) -> Option<Doc> {
        let callee = self.expr(expr.callee()?)?;
        self.call(callee, &expr.args().collect::<Vec<_>>(), CallLayout::Default)
    }

    fn call(&self, callee: Doc, args: &[Expr], layout: CallLayout) -> Option<Doc> {
        if args.is_empty() {
            return Some(callee);
        }
        let items = args
            .iter()
            .map(|arg| self.expr(arg.clone()))
            .collect::<Option<Vec<_>>>()?;
        let is_expanded = self.is_expanded(args, layout);
        Some(group(if is_expanded || layout.has_rows(args) {
            let (fixed, others) = items.split_at(layout.fixed_count());
            concat([
                if is_expanded { force_break() } else { empty() },
                callee,
                concat(fixed.iter().cloned().flat_map(|arg| [space(), arg])),
                self.indent_if_broken(argument_rows(others, layout)),
                soft_break(),
            ])
        } else {
            let fill = Fill {
                items,
                prefix_len: layout.fixed_count(),
                indent: self.options.continuation_indent,
                last_item: self.last_item(args, layout),
            };
            concat([callee, Doc::Fill(fill)])
        }))
    }

    /// Whether the source starts a new row for the arguments that can get rows of
    /// their own.
    ///
    /// If the arguments may instead wrap like words, that alone is not a sign of
    /// separate rows, since wrapped arguments can start on a new row too. Then
    /// there must also be several of them, with a new row after the last.
    fn is_expanded(&self, args: &[Expr], layout: CallLayout) -> bool {
        let row_args = &args[layout.fixed_count()..];
        let (Some(first), Some(last)) = (row_args.first(), row_args.last()) else {
            return false;
        };
        let before = &self.source[..first.text_range().start().into()];
        let starts_row = before[before.trim_end().len()..].contains('\n');
        if layout.has_rows(args) {
            return starts_row;
        }

        let after = &self.source[last.text_range().end().into()..];
        let (after_spaces, closer) = after.split_at(after.len() - after.trim_start().len());
        // A pipeline starts a new row for each stage, whatever the layout of the
        // call before it.
        let ends_row = after_spaces.contains('\n') && !closer.starts_with('|');
        starts_row && ends_row && row_args.len() > 1
    }

    /// How a call with wrapping arguments places its last one. Only the sole
    /// variadic argument of a variadic call can be hugged.
    fn last_item(&self, args: &[Expr], layout: CallLayout) -> LastItem {
        let may_hug = layout == CallLayout::Default || args.len() == layout.fixed_count() + 1;
        match args.last().and_then(parenthesized_call) {
            Some(call) if may_hug && self.breaks_into_rows(&call) => LastItem::Hugged,
            Some(_) if may_hug => LastItem::HuggedIfTooLong,
            _ => LastItem::Ordinary,
        }
    }

    /// Whether a call, or the one it hugs, puts its arguments on separate rows.
    fn breaks_into_rows(&self, call: &Expr) -> bool {
        let (args, layout) = match call {
            Expr::FuncCall(call) => {
                let args = call.args().collect::<Vec<_>>();
                let layout = call.func_name().map_or(CallLayout::Default, |name| {
                    classify_call(self.envdefs, name.get(), args.len())
                });
                (args, layout)
            }
            Expr::ExprCall(call) => (call.args().collect(), CallLayout::Default),
            _ => return false,
        };
        layout.has_rows(&args) || self.is_expanded(&args, layout) || self.last_item(&args, layout) == LastItem::Hugged
    }
}

/// The call in an argument such as `(print .First)`, if it has arguments.
fn parenthesized_call(arg: &Expr) -> Option<Expr> {
    let Expr::Parenthesized(parenthesized) = arg else {
        return None;
    };
    parenthesized.inner_expr().filter(|inner| match inner {
        Expr::FuncCall(call) => call.args().next().is_some(),
        Expr::ExprCall(_) => true,
        _ => false,
    })
}

fn argument_rows(args: &[Doc], layout: CallLayout) -> Doc {
    let args_per_row = match layout {
        CallLayout::Variadic {
            row_style: VariadicRowStyle::KeyValuePairs,
            ..
        } => 2,
        _ => 1,
    };
    concat(args.chunks(args_per_row).flat_map(|row| {
        let (first, others) = row.split_first().expect("chunks are never empty");
        let others = others.iter().cloned().flat_map(|arg| [space(), arg]);
        [soft_line(), first.clone(), concat(others)]
    }))
}

#[cfg(test)]
mod tests {
    use yag_template_envdefs::EnvDefSource;

    use super::{CallLayout, VariadicRowStyle, classify_call};

    fn envdefs() -> yag_template_envdefs::EnvDefs {
        yag_template_envdefs::parse(&[EnvDefSource::new_static(
            "test.ydef",
            concat!(
                "func fixed(value)\n",
                "func values(args...)\n",
                "func parseArgs(first, description, argDefs...)\n",
                "func mixed(first, opts...)\n",
                "func keys(keyvalues...)\n",
                "func Set(opts...)\n",
            ),
        )])
        .unwrap()
    }

    #[test]
    fn call_classification_uses_variadic_signature_shape() {
        let envdefs = envdefs();
        assert_eq!(classify_call(&envdefs, "unknown", 3), CallLayout::Default);
        assert_eq!(classify_call(&envdefs, "fixed", 1), CallLayout::Default);
        assert_eq!(
            classify_call(&envdefs, "values", 3),
            CallLayout::Variadic {
                fixed_count: 0,
                row_style: VariadicRowStyle::Arguments,
            }
        );
        assert_eq!(
            classify_call(&envdefs, "parseArgs", 4),
            CallLayout::Variadic {
                fixed_count: 2,
                row_style: VariadicRowStyle::Arguments,
            }
        );
        assert_eq!(
            classify_call(&envdefs, "mixed", 5),
            CallLayout::Variadic {
                fixed_count: 1,
                row_style: VariadicRowStyle::KeyValuePairs,
            }
        );
    }

    #[test]
    fn expr_callees_do_not_use_function_signature_layouts() {
        let options = crate::FormatOptions {
            max_width: 30,
            ..crate::FormatOptions::default()
        };
        let source = r#"{{.Set "first" "one" "second" "two" "third" "three"}}"#;
        let result = crate::format(source, &envdefs(), &options);
        assert!(result.diagnostics.is_empty());
        assert_eq!(
            result.text,
            "{{ .Set \"first\" \"one\" \"second\"\n\t\"two\" \"third\" \"three\" }}\n"
        );
    }

    #[test]
    fn variadic_calls_require_a_tail_but_key_value_tails_may_be_odd() {
        let envdefs = envdefs();
        assert_eq!(classify_call(&envdefs, "parseArgs", 2), CallLayout::Default);
        assert_eq!(classify_call(&envdefs, "parseArgs", 1), CallLayout::Default);
        for actual_count in [3, 4] {
            assert_eq!(
                classify_call(&envdefs, "keys", actual_count),
                CallLayout::Variadic {
                    fixed_count: 0,
                    row_style: VariadicRowStyle::KeyValuePairs,
                }
            );
        }
    }
}
