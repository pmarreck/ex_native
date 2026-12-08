// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_parser.yrl (decision 0013) and the message of
// invalid_do_error/1 in lib/elixir/src/elixir_tokenizer.erl.

//! The errors the grammar's own Erlang code raises, with Elixir's messages
//! and tokens: `return_error/3` at a token's location `{Line, Column, _}`,
//! and `return_error_with_meta/3` at a node's metadata.

use super::Failure;
use super::terms::{keyfind, small};
use crate::errors::{Message, SyntaxError};
use crate::term::Term;

/// `return_error/3`: an error at a token's location.
pub(super) fn at(location: &Term, message: Message, token: &str) -> Failure {
    let number = |index| match location {
        Term::Tuple(items) => items.get(index).and_then(small).map_or(0, |n| n as usize),
        _ => 0,
    };
    error(number(0), Some(number(1)), message, token)
}

/// `return_error_with_meta/3`: an error at the line and column of a node's
/// metadata, or at its line alone without the `columns` option.
pub(super) fn with_meta(meta: &Term, message: Message, token: &str) -> Failure {
    let number = |key| keyfind(meta, key).and_then(small);
    let line = number("line").expect("a node's metadata has its line");
    let column = number("column").map(|column| column as usize);
    error(line as usize, column, message, token)
}

fn error(line: usize, column: Option<usize>, message: Message, token: &str) -> Failure {
    Failure::Syntax(SyntaxError {
        message,
        token: token.to_owned(),
        ..SyntaxError::new(line, column, "")
    })
}

pub(super) fn text(message: &str) -> Message {
    Message::Text(message.to_owned())
}

/// `build_op/3` on `//` after anything but a range.
pub(super) const RANGE_STEP: &str = "the range step operator (//) must immediately follow the range definition operator (..), for example: 1..9//2. If you wanted to define a default argument, use (\\\\) instead. Syntax error before: ";

/// `build_fn/3` on a body without clauses.
pub(super) const FN_WITHOUT_CLAUSES: &str =
    "expected anonymous functions to be defined with -> inside: ";

/// `error_invalid_stab/1`.
pub(super) const INVALID_STAB: &str = "unexpected operator ->. If you want to define multiple clauses, the first expression must use ->. Syntax error before: ";

/// `error_bad_atom/1`.
pub(super) const BAD_ATOM: &str = "atom cannot be followed by an alias. If the '.' was meant to be part of the atom's name, the atom name must be quoted. Syntax error before: ";

/// `bad_keyword/3`, for a `tuple` or a `bitstring`.
pub(super) fn bad_keyword(context: &str) -> Message {
    Message::Text(format!(
        "unexpected keyword list inside {context}. Did you mean to write a map (using %{{...}}) or a list (using [...]) instead? Syntax error after: "
    ))
}

/// `maybe_bad_keyword_call_follow_up/3`.
pub(super) const CALL_FOLLOW_UP: &str = "unexpected expression after keyword list. Keyword lists must always come as the last argument. Therefore, this is not allowed:\n\n    function_call(1, some: :option, 2)\n\nInstead, wrap the keyword in brackets:\n\n    function_call(1, [some: :option], 2)\n\nSyntax error after: ";

/// `maybe_bad_keyword_data_follow_up/3`.
pub(super) const DATA_FOLLOW_UP: &str = "unexpected expression after keyword list. Keyword lists must always come last in lists and maps. Therefore, this is not allowed:\n\n    [some: :value, :another]\n    %{some: :value, another => value}\n\nInstead, reorder it to be the last entry:\n\n    [:another, some: :value]\n    %{another => value, some: :value}\n\nSyntax error after: ";

/// `error_no_parens_strict/1`.
pub(super) const NO_PARENS_STRICT: &str = "unexpected parentheses. If you are making a function call, do not insert spaces between the function name and the opening parentheses. Syntax error before: ";

/// `error_no_parens_many_strict/1`.
pub(super) const NO_PARENS_MANY: &str = "unexpected comma. Parentheses are required to solve ambiguity in nested calls.\n\nThis error happens when you have nested function calls without parentheses. For example:\n\n    parent_call a, nested_call b, c, d\n\nIn the example above, we don't know if the parameters \"c\" and \"d\" apply to the function \"parent_call\" or \"nested_call\". You can solve this by explicitly adding parentheses:\n\n    parent_call a, nested_call(b, c, d)\n\nOr by adding commas (in case a nested call is not intended):\n\n    parent_call a, nested_call, b, c, d\n\nElixir cannot compile otherwise. Syntax error before: ";

/// `error_no_parens_container_strict/1`.
pub(super) const NO_PARENS_CONTAINER: &str = "unexpected comma. Parentheses are required to solve ambiguity inside containers.\n\nThis error may happen when you forget a comma in a list or other container:\n\n    [a, b c, d]\n\nOr when you have ambiguous calls:\n\n    [function a, b, c]\n\nIn the example above, we don't know if the values \"b\" and \"c\" belongs to the list or the function \"function\". You can solve this by explicitly adding parentheses:\n\n    [one, function(a, b, c)]\n\nElixir cannot compile otherwise. Syntax error before: ";

/// `error_too_many_access_syntax/1`.
pub(super) const TOO_MANY_ACCESS: &str = "too many arguments when accessing a value. The value[key] notation in Elixir expects either a single argument or a keyword list. The following examples are allowed:\n\n    value[one]\n    value[one: 1, two: 2]\n    value[[one, two, three]]\n\nThese are invalid:\n\n    value[1, 2, 3]\n    value[one, two, three]\n\nSyntax error after: ";

/// `error_invalid_kw_identifier/1`: `do:` gets the tokenizer's
/// `invalid_do_error/1`, any other keyword a plain syntax error.
pub(super) fn invalid_kw_identifier(location: &Term, keyword: &str) -> Failure {
    if keyword == "do" {
        let message = Message::Pair("unexpected keyword: ".to_owned(), INVALID_DO.to_owned());
        return at(location, message, "do:");
    }
    at(
        location,
        text("syntax error before: "),
        &format!("'{keyword}:'"),
    )
}

/// The suffix of `elixir_tokenizer:invalid_do_with_fn_error/1`, for `do`
/// right after `fn`.
pub(crate) const INVALID_DO_WITH_FN: &str = ". Anonymous functions are written as:\n\n    fn pattern -> expression end\n\nPlease remove the \"do\" keyword";

/// The suffix of `elixir_tokenizer:invalid_do_error/1`.
pub(crate) const INVALID_DO: &str = ". In case you wanted to write a \"do\" expression, you must either use do-blocks or separate the keyword argument with comma. For example, you should either write:\n\n    if some_condition? do\n      :this\n    else\n      :that\n    end\n\nor the equivalent construct:\n\n    if(some_condition?, do: :this, else: :that)\n\nwhere \"some_condition?\" is the first argument and the second argument is a keyword list.\n\nYou may see this error if you forget a trailing comma before the \"do\" in a \"do\" block";

/// The message of the `UnicodeConversionError` `build_list_string/2`
/// catches for a charlist that is not valid UTF-8: the bytes from the
/// first invalid one, or of an incomplete last character, as Elixir
/// inspects a binary (at most 50 of them).
pub(super) fn invalid_encoding(bytes: &[u8]) -> Message {
    let (kind, rest) = match std::str::from_utf8(bytes) {
        Ok(_) => ("invalid", &bytes[bytes.len()..]),
        Err(error) => match error.error_len() {
            Some(_) => ("invalid", &bytes[error.valid_up_to()..]),
            None => ("incomplete", &bytes[error.valid_up_to()..]),
        },
    };
    let shown: Vec<String> = rest.iter().take(50).map(|b| b.to_string()).collect();
    let more = if rest.len() > 50 { ", ..." } else { "" };
    Message::Text(format!(
        "{kind} encoding starting at <<{}{more}>>",
        shown.join(", ")
    ))
}
