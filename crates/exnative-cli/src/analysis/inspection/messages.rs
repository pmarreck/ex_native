//! The program's own inspectors that an error message can call.
use super::*;

impl Analyzer<'_> {
    /// The text of each struct with its own Inspect implementation, by
    /// layout, and the functions that only these texts call. A layout whose
    /// implementation has no native form, or could raise, has no entry.
    pub(in crate::analysis) fn message_inspections(
        &mut self,
        span: &Span,
    ) -> (BTreeMap<usize, TypedExpr>, BTreeSet<FunctionId>) {
        let structs: Vec<_> = self
            .shapes
            .iter()
            .filter(|(_, shape)| {
                matches!(shape, Shape::Struct { module, .. } if self.shapes.has_own_inspection(module))
            })
            .map(|(id, _)| (id, self.shapes.witness(id)))
            .collect();
        // Exception.message/1 inspects with `pretty: true`.
        let pretty = TypedExpr {
            id: "message.pretty".into(),
            span: span.clone(),
            ty: self.shapes.atom("true"),
            kind: ExprKind::Atom("true".into()),
        };
        let fields = BTreeMap::from([("pretty".to_owned(), Rc::new(pretty))]);
        let mut texts = BTreeMap::new();
        let mut only_messages = BTreeSet::new();
        for (id, ty) in structs {
            let Some(implementation) = self.custom_inspection(ty) else {
                continue;
            };
            let known: BTreeSet<_> = self.lowered.keys().cloned().collect();
            // An inspector that is called reads no application setting.
            let env = std::mem::take(&mut self.env);
            let state = (
                self.reachability.clone(),
                self.recursive.clone(),
                (self.actor_message, self.actor_exit, self.ets_row),
            );
            let value = TypedExpr {
                id: format!("message.{implementation}"),
                span: span.clone(),
                ty,
                kind: ExprKind::CustomInspectInput,
            };
            let text = self.custom_inspection_call(implementation, value, &fields, None, Some(80));
            let added = self.lowered.keys().filter(|id| !known.contains(*id));
            if let Ok(text) = text {
                only_messages.extend(added.cloned());
                texts.insert(id, text);
            } else {
                // The message shows the name of the struct without fields,
                // and nothing of the implementation reaches the program.
                self.lowered.retain(|id, _| known.contains(id));
                let lowered = &self.lowered;
                for instances in self.instances.values_mut() {
                    instances.retain(|_, instance| lowered.contains_key(instance));
                }
                self.active.clear();
                self.stack.clear();
                let actor;
                (self.reachability, self.recursive, actor) = state;
                (self.actor_message, self.actor_exit, self.ets_row) = actor;
            }
            self.env = env;
        }
        (texts, only_messages)
    }
}
