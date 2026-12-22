//! Keep the runtime list operations intact. A literal list can give
//! hd/1 a more precise atom type than the common element layout.
use super::{Analyzer, ExprKind, ListAccess, Shape, Type, TypedExpr};

fn literal_head(mut list: &TypedExpr) -> Option<&TypedExpr> {
    let mut skip = 0;
    while let ExprKind::ListAccess(ListAccess::Tail, input) = &list.kind {
        skip += 1;
        list = input;
    }
    let ExprKind::List { items, tail: None } = &list.kind else {
        return None;
    };
    items.get(skip)
}

impl Analyzer<'_> {
    pub(super) fn list_access(
        &mut self,
        operation: ListAccess,
        value: TypedExpr,
    ) -> (Type, ExprKind) {
        let mut output = Vec::new();
        for &member in self.shapes.alternatives(&value.ty) {
            match self.shapes.get(member) {
                Some(Shape::ImproperList { item, terminal }) => match operation {
                    ListAccess::Head => output.push(*item),
                    ListAccess::Tail => output.extend([member, *terminal]),
                },
                Some(Shape::ImproperCons { head, tail }) => output.push(match operation {
                    ListAccess::Head => *head,
                    ListAccess::Tail => *tail,
                }),
                Some(Shape::RecursiveList(leaf)) => {
                    if operation == ListAccess::Head {
                        output.push(*leaf);
                    }
                    output.push(member);
                }
                _ if let Some(element) = self.shapes.list_element(member).flatten() => {
                    output.push(match operation {
                        ListAccess::Head => element,
                        ListAccess::Tail => member,
                    });
                }
                _ => {}
            }
        }
        let ty = if output.is_empty() {
            Type::ATOM
        } else {
            self.shapes.union(output)
        };
        // All atoms have the same representation. Preserve the
        // selected key without changing evaluation or exceptions.
        let ty = if operation == ListAccess::Head
            && ty.is_atom()
            && let Some(item) = literal_head(&value)
            && self.shapes.exact_atoms(item.ty).is_some()
        {
            item.ty
        } else {
            ty
        };
        (ty, ExprKind::ListAccess(operation, Box::new(value)))
    }
}
