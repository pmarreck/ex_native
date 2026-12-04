use super::{Representation, Shape, Type, references};

const INVALID: &str = r#"RuntimeError::BifArgument("  * 1st argument: not an iodata term\n")"#;

pub(super) fn result(ty: Type, length: bool, rep: Representation<'_>) -> String {
    let initialize = if length { "0i64" } else { "Vec::<u8>::new()" };
    let result = match (length, rep.bigint) {
        (true, true) => "Integer::Small(_iodata)",
        (true, false) => "_iodata",
        (false, _) => "Binary::from_buffer(_iodata)",
    };
    let copy = visit("&_source", ty, false, length, rep);
    format!("let mut _iodata = {initialize}; {copy}; {result}")
}

pub(super) fn append_element(ty: Type, rep: Representation<'_>) -> String {
    visit("&_source", ty, true, false, rep)
}

fn visit(
    value: &str,
    ty: Type,
    byte_allowed: bool,
    length: bool,
    rep: Representation<'_>,
) -> String {
    references::variants(value, ty, "_part", rep.shapes, |part, ty| {
        match (ty, rep.shapes.get(ty)) {
            (Type::Binary, _) => bytes(part, length),
            (Type::Bitstring, _) => {
                let consume = if length {
                    add_length("_bits / 8")
                } else {
                    bytes("_binary", false)
                };
                let packed = if length {
                    ""
                } else {
                    "let _binary = _view.binary_slice(0, _bits);"
                };
                format!(
                    "{{ let _view = ({part}).bit_view(); let _bits = _view.bit_length();
                       if !_bits.is_multiple_of(8) {{ return Err({INVALID}); }}
                       {packed} {consume} }}"
                )
            }
            (Type::Integer, _) if byte_allowed => byte(part, length, rep.bigint),
            (_, Some(Shape::ImproperCons { head, tail })) => {
                let head = visit(&format!("&({part}).0"), *head, true, length, rep);
                let tail = visit(&format!("&({part}).1"), *tail, false, length, rep);
                format!("{{ {head}; {tail}; }}")
            }
            (_, Some(Shape::ImproperList { item, terminal })) => {
                let items = list(&format!("&({part}).0"), *item, length, rep);
                let tail = visit(&format!("&({part}).1"), *terminal, false, length, rep);
                format!("{{ {items}; {tail}; }}")
            }
            (_, Some(Shape::RecursiveList(leaf))) => {
                let leaf = visit("_leaf", *leaf, true, length, rep);
                format!(
                    "{{ let mut _frames = vec![({part}).iter()];
                       while let Some(_frame) = _frames.last_mut() {{
                           match _frame.next() {{
                               Some(RecursiveItem::Leaf(_leaf)) => {{ {leaf}; }},
                               Some(RecursiveItem::Branch(_list)) => _frames.push(_list.iter()),
                               None => {{ _frames.pop(); }}
                           }}
                       }} }}"
                )
            }
            _ => match rep.shapes.list_element(ty) {
                Some(None) => "()".into(),
                Some(Some(element)) => list(part, element, length, rep),
                None => format!("return Err({INVALID})"),
            },
        }
    })
}

fn list(value: &str, element: Type, length: bool, rep: Representation<'_>) -> String {
    let item = visit("_item", element, true, length, rep);
    format!("for _item in ({value}).iter() {{ {item}; }}")
}

fn byte(value: &str, length: bool, bigint: bool) -> String {
    let checked = if bigint {
        format!("match {value} {{ Integer::Small(value) => u8::try_from(*value).ok(), _ => None }}")
    } else {
        format!("u8::try_from(*({value})).ok()")
    };
    let consume = if length {
        add_length("1")
    } else {
        "_iodata.push(_byte)".into()
    };
    format!("{{ let _byte = ({checked}).ok_or({INVALID})?; {consume} }}")
}

fn bytes(value: &str, length: bool) -> String {
    if length {
        add_length(&format!("({value}).byte_length()"))
    } else {
        format!("_iodata.extend_from_slice(({value}).as_bytes())")
    }
}

fn add_length(value: &str) -> String {
    format!(
        "_iodata = _iodata.checked_add(i64::try_from({value}).map_err(|_| {INVALID})?).ok_or({INVALID})?"
    )
}
