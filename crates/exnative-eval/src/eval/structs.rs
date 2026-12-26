//! Kernel's run-time constructors as called from compile-time helpers.
use super::{Evaluated, Frame, Value, get, put, unsupported};
use crate::comprehensions::elements_in;

impl Frame<'_> {
    pub(super) fn build_struct(&self, strict: bool, args: Vec<Value>) -> Evaluated<Value> {
        let mut args = args.into_iter();
        let target = args.next().expect("struct takes a module or a struct");
        let fields = args.next().unwrap_or_else(|| Value::list(vec![]));
        let tag = Value::atom("__struct__");
        let mut entries = match target {
            Value::Atom(module) => {
                // __struct__/1 checks required fields even when the caller
                // omitted the second argument. __struct__/0 gives defaults.
                let args = if strict { vec![fields.clone()] } else { vec![] };
                let result = self.call(&module, "__struct__", args, false)?;
                let Value::Map(entries) = result else {
                    return unsupported("a constructor returning a non-map");
                };
                if !matches!(get(&entries, &tag), Some(Value::Atom(name)) if *name == module) {
                    return unsupported(format!("invalid struct returned by {module}.__struct__"));
                }
                if strict {
                    return Ok(Value::Map(entries));
                }
                entries
            }
            Value::Map(entries)
                if !strict && matches!(get(&entries, &tag), Some(Value::Atom(_))) =>
            {
                entries
            }
            _ => return unsupported("a struct constructor with an unsupported target"),
        };
        // The order of a plain map cannot affect this update. Its keys
        // are unique. A list may repeat a key, with the last value winning.
        for pair in elements_in(fields, true)? {
            let Value::Tuple(pair) = pair else {
                return unsupported("a non-pair in Kernel.struct/2");
            };
            let Ok([key, value]) = <[Value; 2]>::try_from(pair) else {
                return unsupported("a non-pair in Kernel.struct/2");
            };
            if !matches!(&key, Value::Atom(name) if name == "__struct__")
                && get(&entries, &key).is_some()
            {
                put(&mut entries, key, value);
            }
        }
        Ok(Value::Map(entries))
    }
}
