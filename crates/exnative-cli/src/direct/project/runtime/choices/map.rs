//! Each branch replaces the map. Track absence separately from values
//! that fail an atom guard, including across three or more case arms.
use super::BootValue;

pub(super) fn join_field(pair: [Option<BootValue>; 2]) -> BootValue {
    use BootValue::*;
    let mut absent = false;
    let mut non_atom = false;
    let mut atoms = Vec::new();
    for value in pair {
        match value {
            None => absent = true,
            Some(NonAtom) => non_atom = true,
            Some(Choices(items)) => atoms.extend(items),
            Some(Partial {
                atoms: items,
                absent: missing,
                non_atom: other,
            }) => {
                absent |= missing;
                non_atom |= other;
                atoms.extend(items);
            }
            Some(Dynamic | Keyword | Map | OpenMap) => return Dynamic,
        }
    }
    Partial {
        atoms,
        absent,
        non_atom,
    }
}
