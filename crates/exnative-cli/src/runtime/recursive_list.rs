#[derive(Clone)]
enum RecursiveItem<T> {
    Leaf(T),
    Branch(List<Self>),
}

fn flatten_recursive_list<T>(list: &List<RecursiveItem<T>>, mut visit: impl FnMut(&T)) {
    let mut pending = vec![list.iter()];
    while let Some(items) = pending.last_mut() {
        match items.next() {
            Some(RecursiveItem::Leaf(leaf)) => visit(leaf),
            Some(RecursiveItem::Branch(branch)) => pending.push(branch.iter()),
            None => {
                pending.pop();
            }
        }
    }
}

fn equal_recursive_lists<T, U>(
    left: &List<RecursiveItem<T>>,
    right: &List<RecursiveItem<U>>,
    eq: impl Fn(&T, &U) -> bool,
) -> bool {
    let mut pending = vec![(left.iter(), right.iter())];
    while let Some((left, right)) = pending.last_mut() {
        match (left.next(), right.next()) {
            (None, None) => {
                pending.pop();
            }
            (Some(RecursiveItem::Leaf(left)), Some(RecursiveItem::Leaf(right)))
                if eq(left, right) => {}
            (Some(RecursiveItem::Branch(left)), Some(RecursiveItem::Branch(right)))
                if left.len() == right.len() =>
            {
                pending.push((left.iter(), right.iter()));
            }
            _ => return false,
        }
    }
    true
}

fn map_recursive_list<T, U>(
    list: &List<RecursiveItem<T>>,
    convert: &impl Fn(&T) -> U,
) -> List<RecursiveItem<U>> {
    let items = list
        .iter()
        .map(|item| match item {
            RecursiveItem::Leaf(value) => RecursiveItem::Leaf(convert(value)),
            RecursiveItem::Branch(branch) => {
                RecursiveItem::Branch(map_recursive_list(branch, convert))
            }
        })
        .collect::<Vec<_>>();
    List::from_values(items.into_iter())
}

fn inspect_recursive_list<T>(
    list: &List<RecursiveItem<T>>,
    inspect: &impl Fn(&T) -> String,
) -> String {
    inspect_sequence(
        "[",
        "]",
        list.iter().map(|item| match item {
            RecursiveItem::Leaf(value) => inspect(value),
            RecursiveItem::Branch(branch) => inspect_recursive_list(branch, inspect),
        }),
    )
}
