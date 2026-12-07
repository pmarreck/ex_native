use super::{Representation, Shape, Type, references};

pub(super) fn argument(value: &str, ty: Type, rep: Representation<'_>) -> String {
    references::variants(value, ty, "_name", rep.shapes, |value, ty| {
        if ty == Type::Binary {
            return format!("Some(FilelibName::Binary((*({value})).clone()))");
        }
        let write = characters(value, ty, false, rep);
        format!(
            "{{ let mut _points = Vec::<u32>::new(); let mut _valid = true;
               {write};
               if _valid {{ Some(FilelibName::Characters(_points)) }} else {{ None }} }}"
        )
    })
}

fn characters(value: &str, ty: Type, point_allowed: bool, rep: Representation<'_>) -> String {
    references::variants(value, ty, "_part", rep.shapes, |part, ty| {
        match (ty, rep.shapes.get(ty)) {
            (Type::Atom(_), _) => format!("_points.extend(({part}).chars().map(u32::from))"),
            (Type::Integer, _) if point_allowed => {
                let checked = if rep.bigint {
                    format!(
                        "match {part} {{ Integer::Small(point) => u32::try_from(*point).ok(), _ => None }}"
                    )
                } else {
                    format!("u32::try_from(*({part})).ok()")
                };
                format!(
                    "match {checked} {{ Some(point) => _points.push(point), None => _valid = false }}"
                )
            }
            (_, Some(Shape::ImproperCons { head, tail })) => {
                let head = characters(&format!("&({part}).0"), *head, true, rep);
                let tail = characters(&format!("&({part}).1"), *tail, false, rep);
                format!("{{ {head}; {tail}; }}")
            }
            (_, Some(Shape::ImproperList { item, terminal })) => {
                let items = list(&format!("&({part}).0"), *item, rep);
                let tail = characters(&format!("&({part}).1"), *terminal, false, rep);
                format!("{{ {items}; {tail}; }}")
            }
            (_, Some(Shape::RecursiveList(element))) => {
                let leaf = characters("_leaf", *element, true, rep);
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
                Some(Some(element)) => list(part, element, rep),
                None => "_valid = false".into(),
            },
        }
    })
}

fn list(value: &str, element: Type, rep: Representation<'_>) -> String {
    let item = characters("_item", element, true, rep);
    format!("for _item in ({value}).iter() {{ {item}; }}")
}
