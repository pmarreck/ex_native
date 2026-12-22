use super::{Representation, Shape, Type, references};
use crate::analysis::IodataOperation;

const INVALID: &str = r#"RuntimeError::BifArgument("  * 1st argument: not an iodata term\n")"#;
const INVALID_LIST: &str = r#"RuntimeError::BifArgument("  * 1st argument: not an iolist term\n")"#;

pub(super) fn result(ty: Type, operation: IodataOperation, rep: Representation<'_>) -> String {
    let length = operation == IodataOperation::Length;
    let initialize = if length { "0i64" } else { "Vec::<u8>::new()" };
    let result = match (length, rep.bigint) {
        (true, true) => "Integer::Small(_buffer)",
        (true, false) => "_buffer",
        (false, _) => "Binary::from_buffer(_buffer)",
    };
    let list = operation == IodataOperation::ListToBinary;
    let invalid = if list { INVALID_LIST } else { INVALID };
    let mut walker = Walker {
        rep,
        length,
        invalid,
        helpers: vec![],
    };
    let copy = if list {
        references::variants("&_source", ty, "_root", rep.shapes, |root, layout| {
            if rep.shapes.is_elixir_list(layout) {
                walker.visit(root, layout, false)
            } else {
                format!("return Err({INVALID_LIST})")
            }
        })
    } else {
        walker.visit("&_source", ty, false)
    };
    let helpers = walker.definitions();
    format!(
        "{helpers} let mut _buffer = {initialize}; let _iodata = &mut _buffer; {copy}; {result}"
    )
}

pub(super) fn append_element(ty: Type, rep: Representation<'_>) -> String {
    let mut walker = Walker {
        rep,
        length: false,
        invalid: INVALID,
        helpers: vec![],
    };
    let append = walker.visit("&_source", ty, true);
    format!("{} {append}", walker.definitions())
}

struct Walker<'a> {
    rep: Representation<'a>,
    length: bool,
    invalid: &'static str,
    helpers: Vec<(Type, bool, String)>,
}

impl Walker<'_> {
    fn definitions(self) -> String {
        self.helpers.into_iter().map(|(_, _, body)| body).collect()
    }

    fn visit(&mut self, value: &str, ty: Type, byte_allowed: bool) -> String {
        if !self.rep.shapes.is_cons_slot(ty) {
            return self.expand(value, ty, byte_allowed);
        }
        // A cons head may refer back to this layout. Reserve the helper
        // before descending. Bytes are valid as elements but never tails.
        let index = self.helpers.iter().position(|(slot, allowed, _)| {
            self.rep.shapes.same_repr(*slot, ty) && *allowed == byte_allowed
        }).unwrap_or_else(|| {
            let index = self.helpers.len();
            self.helpers.push((ty, byte_allowed, String::new()));
            let body = self.expand("_input", ty, byte_allowed);
            let input = self.rep.rust_type(ty);
            let output = if self.length { "i64" } else { "Vec<u8>" };
            self.helpers[index].2 = format!(
                "fn _visit_{index}(_input: &{input}, _iodata: &mut {output}) -> Result<(), RuntimeError> {{ {body}; Ok(()) }} "
            );
            index
        });
        format!("_visit_{index}({value}, _iodata)?")
    }

    fn expand(&mut self, value: &str, ty: Type, byte_allowed: bool) -> String {
        let (rep, length, invalid) = (self.rep, self.length, self.invalid);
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
                       if !_bits.is_multiple_of(8) {{ return Err({invalid}); }}
                       {packed} {consume} }}"
                    )
                }
                (Type::Integer, _) if byte_allowed => byte(part, length, rep.bigint, invalid),
                (_, Some(Shape::ImproperCons { head, tail })) => {
                    let head = self.visit(&format!("&({part}).0"), *head, true);
                    let tail = self.visit(&format!("&({part}).1"), *tail, false);
                    format!("{{ {head}; {tail}; }}")
                }
                (_, Some(Shape::ImproperList { item, terminal })) => {
                    let items = self.list(&format!("&({part}).0"), *item);
                    let tail = self.visit(&format!("&({part}).1"), *terminal, false);
                    format!("{{ {items}; {tail}; }}")
                }
                (_, Some(Shape::RecursiveList(leaf))) => {
                    let leaf = self.visit("_leaf", *leaf, true);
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
                    Some(Some(element)) => self.list(part, element),
                    None => format!("return Err({invalid})"),
                },
            }
        })
    }

    fn list(&mut self, value: &str, element: Type) -> String {
        let item = self.visit("_item", element, true);
        format!("for _item in ({value}).iter() {{ {item}; }}")
    }
}

fn byte(value: &str, length: bool, bigint: bool, invalid: &str) -> String {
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
    format!("{{ let _byte = ({checked}).ok_or({invalid})?; {consume} }}")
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
        "*_iodata = _iodata.checked_add(i64::try_from({value}).map_err(|_| {INVALID})?).ok_or({INVALID})?"
    )
}
