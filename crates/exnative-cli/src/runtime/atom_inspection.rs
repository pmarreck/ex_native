mod atom_inspection {
    use super::quoted_text;

    pub(super) fn literal(atom: &str) -> String {
        match atom {
            "false" | "nil" | "true" => atom.into(),
            _ => match spelling(atom) {
                Spelling::Alias => match atom.strip_prefix("Elixir.") {
                    Some(name) if name != "Elixir" && !name.starts_with("Elixir.") => name.into(),
                    _ => atom.into(),
                },
                Spelling::Quoted | Spelling::QuotedOperator => format!(":{}", quoted_text(atom)),
                Spelling::Identifier | Spelling::Operator | Spelling::LiteralOnly => {
                    format!(":{atom}")
                }
            },
        }
    }

    pub(super) fn key(atom: &str) -> String {
        match spelling(atom) {
            Spelling::Alias | Spelling::Quoted | Spelling::QuotedOperator => quoted_text(atom),
            Spelling::Identifier | Spelling::Operator | Spelling::LiteralOnly => atom.into(),
        }
    }

    pub(super) fn function(atom: &str) -> String {
        match spelling(atom) {
            Spelling::Identifier | Spelling::Operator | Spelling::QuotedOperator => atom.into(),
            Spelling::Alias | Spelling::LiteralOnly | Spelling::Quoted => quoted_text(atom),
        }
    }

    enum Spelling {
        Alias,
        Identifier,
        Operator,
        LiteralOnly,
        QuotedOperator,
        Quoted,
    }

    fn spelling(atom: &str) -> Spelling {
        if atom == "Elixir" || atom.strip_prefix("Elixir.").is_some_and(valid_alias) {
            return Spelling::Alias;
        }
        // Special forms and operators are permitted independently of identifiers.
        match atom {
            "%" | "%{}" | "{}" | "<<>>" | "." | ".." | "..." | "..//" | "->" => {
                Spelling::LiteralOnly
            }
            "::" | "^^^" | "~~~" | "<|>" => Spelling::QuotedOperator,
            "&" | "!" | "^" | "@" | "<-" | "\\\\" | "|" | "=" | "||" | "|||" | "&&" | "&&&"
            | "==" | "!=" | "=~" | "===" | "!==" | "<" | "<=" | ">=" | ">" | "|>" | "<<<"
            | ">>>" | "<~" | "~>" | "<<~" | "~>>" | "<~>" | "++" | "--" | "<>" | "+++" | "---"
            | "+" | "-" | "*" | "/" | "**" => Spelling::Operator,
            _ => identifier(atom),
        }
    }

    fn valid_alias(name: &str) -> bool {
        name.split('.').all(|part| {
            part.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        })
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Letter {
        Upper,
        Start,
        Continue,
    }

    /*exn:unicode support*/

    fn identifier(atom: &str) -> Spelling {
        let name = atom.strip_suffix(['?', '!']).unwrap_or(atom);
        let mut chars = name.chars();
        let Some(first) = chars.next() else {
            return Spelling::Quoted;
        };
        let Some((initial, first_scripts)) = character(first) else {
            return Spelling::Quoted;
        };
        if initial == Letter::Continue {
            return Spelling::Quoted;
        }
        let mut scripts = first_scripts;
        for point in chars {
            let Some((_, membership)) = character(point) else {
                return Spelling::Quoted;
            };
            scripts &= membership;
        }

        let literal_only = initial == Letter::Upper || name.contains('@');
        if !name.is_ascii() && !valid_unicode_identifier(name, scripts, literal_only) {
            return Spelling::Quoted;
        }
        if literal_only {
            Spelling::LiteralOnly
        } else {
            Spelling::Identifier
        }
    }

    fn character(point: char) -> Option<(Letter, u128)> {
        match point {
            'A'..='Z' => Some((Letter::Upper, LATIN)),
            'a'..='z' => Some((Letter::Start, LATIN)),
            '_' => Some((Letter::Start, ALL_SCRIPTS)),
            '0'..='9' | '@' => Some((Letter::Continue, ALL_SCRIPTS)),
            point => unicode_character(point),
        }
    }
}

use atom_inspection::function as atom_function_name;
use atom_inspection::key as atom_key;
use atom_inspection::literal as inspect_atom;
