use super::{Analyzer, ExprKind, Type, TypedExpr};
use crate::diagnostic::{Diagnostic, Span};

#[derive(Clone, Copy)]
pub enum Input {
    Callback,
    Left,
    Right,
}

impl Input {
    pub fn name(self) -> &'static str {
        match self {
            Self::Callback => "_diff_callback",
            Self::Left => "_diff_left",
            Self::Right => "_diff_right",
        }
    }
}

pub struct NestedDiff {
    pub callback: TypedExpr,
    pub computation: Option<TypedExpr>,
    pub fragment: Option<(Type, Type)>,
}

impl Analyzer<'_> {
    pub(super) fn list_myers(
        &mut self,
        left: TypedExpr,
        right: TypedExpr,
        callback: Option<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let label = if callback.is_some() {
            "List.myers_difference/3"
        } else {
            "List.myers_difference/2"
        };
        let mut domain = |subject: &TypedExpr| {
            self.list_domain(subject.ty).ok_or_else(|| {
                self.reject(
                    "EXN-TYPE",
                    format!("{label} requires typed proper lists"),
                    &subject.span,
                )
            })
        };
        let domains = [domain(&left)?, domain(&right)?];
        let items: Vec<_> = domains.iter().filter_map(|(_, element)| *element).collect();
        let element = (!items.is_empty()).then(|| self.shapes.union(items));
        let pair = element.map(|element| {
            let items = self.shapes.list(Some(element));
            self.shapes.tuple(vec![Type::Atom, items])
        });
        let nested = callback
            .map(|callback| {
                let active = domains.iter().all(|(_, element)| element.is_some());
                self.nested_diff(&left.id, element.filter(|_| active), callback, span)
            })
            .transpose()?
            .map(Box::new);
        let script_item = match (pair, nested.as_ref().and_then(|diff| diff.fragment)) {
            (Some(pair), Some((_, fragment))) => Some(self.shapes.union(vec![pair, fragment])),
            (pair, _) => pair,
        };
        Ok((
            self.shapes.list(script_item),
            ExprKind::ListMyers {
                left: Box::new(left),
                right: Box::new(right),
                domains,
                element,
                pair,
                nested,
            },
        ))
    }

    fn nested_diff(
        &mut self,
        id: &str,
        element: Option<Type>,
        callback: TypedExpr,
        span: &Span,
    ) -> Result<NestedDiff, Diagnostic> {
        if !self
            .shapes
            .alternatives(&callback.ty)
            .iter()
            .all(|&ty| self.shapes.function_arity(ty) == Some(2))
        {
            return Err(self.reject(
                "EXN-TYPE",
                "List.myers_difference/3 requires a two-argument callback",
                &callback.span,
            ));
        }
        let Some(element) = element else {
            return Ok(NestedDiff {
                callback,
                computation: None,
                fragment: None,
            });
        };
        let input = |ty, input: Input| TypedExpr {
            id: format!("{id}.{}", input.name()),
            span: span.clone(),
            ty,
            kind: ExprKind::ListMyersInput(input),
        };
        let (ty, kind) = self.invoke_values(
            &format!("{id}.difference"),
            span,
            input(callback.ty, Input::Callback),
            vec![input(element, Input::Left), input(element, Input::Right)],
        )?;
        let scripts: Vec<_> = self
            .shapes
            .alternatives(&ty)
            .iter()
            .copied()
            .filter(|&ty| ty != Type::Atom)
            .collect();
        if !scripts.iter().all(|&ty| self.shapes.is_list_domain(ty)) {
            return Err(self.reject(
                "EXN-TYPE",
                "List.myers_difference/3 requires a callback returning a list or nil",
                &callback.span,
            ));
        }
        let fragment = (!scripts.is_empty()).then(|| {
            let script = self.shapes.union(scripts);
            (script, self.shapes.tuple(vec![Type::Atom, script]))
        });
        let computation = TypedExpr {
            id: format!("{id}.nested_diff"),
            span: span.clone(),
            ty,
            kind,
        };
        Ok(NestedDiff {
            callback,
            computation: Some(computation),
            fragment,
        })
    }
}
