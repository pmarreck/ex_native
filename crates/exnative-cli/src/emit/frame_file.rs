//! The compiled file a native stack frame names, for frames whose origin
//! is an anonymous function.

use crate::analysis::FunctionId;

/// The definition that holds an anonymous function BEAM names
/// `-name/arity-fun-N-`, such as a lifted `fn` or the function Elixir
/// compiles a `with`'s `else` into. BEAM names such a function's file as
/// its module's compiled file, so its frames take the enclosing
/// definition's compiled spelling, which a definition has only when none
/// of its clauses, its anonymous functions' included, names a file.
pub(super) fn enclosing_definition(origin: &FunctionId) -> Option<FunctionId> {
    let (definition, number) = origin.name.strip_prefix('-')?.rsplit_once("-fun-")?;
    let number = number.strip_suffix('-')?;
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let (name, arity) = definition.rsplit_once('/')?;
    Some(FunctionId::new(&origin.module, name, arity.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enclosing(name: &str) -> Option<(String, usize)> {
        enclosing_definition(&FunctionId::new("Elixir.Keyword", name, 3)).map(|id| {
            assert_eq!(id.module, "Elixir.Keyword");
            (id.name, id.arity)
        })
    }

    #[test]
    fn names_the_definition_of_an_anonymous_function() {
        assert_eq!(enclosing("-merge/3-fun-0-"), Some(("merge".into(), 3)));
        assert_eq!(enclosing("-main/0-fun-12-"), Some(("main".into(), 0)));
        assert_eq!(enclosing("-a/b/2-fun-1-"), Some(("a/b".into(), 2)));
    }

    #[test]
    fn leaves_other_names_alone() {
        for name in [
            "merge",
            "-merge/3-fun-x-",
            "-merge/3-fun--",
            "-merge/3-fun-0",
            "merge/3-fun-0-",
            "-merge-fun-0-",
            "-merge/three-fun-0-",
        ] {
            assert_eq!(enclosing(name), None, "{name}");
        }
    }
}
