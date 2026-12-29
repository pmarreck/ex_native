use super::{Analyzer, BinaryOp, ExprKind, FunctionId, Type, TypedExpr};
use crate::analysis::Capability;
use crate::wire::{BitSegment, Clause, Expr, Node, NumericBitSize, Pattern, PatternNode};

impl Analyzer<'_> {
    pub(super) fn bit_population_fold(
        &mut self,
        function: &FunctionId,
        params: &[(u32, Type)],
        subjects: &[TypedExpr],
        clauses: &[Clause],
    ) -> Option<(Type, ExprKind)> {
        let [(input_version, input), (accumulator_version, Type::Integer)] = params else {
            return None;
        };
        if !self
            .shapes
            .alternatives(input)
            .iter()
            .all(|ty| ty.is_bit_sequence())
            || !population_clauses(function, clauses)
        {
            return None;
        }

        let variable_value = |index: usize, version, ty| TypedExpr {
            id: subjects[index].id.clone(),
            span: subjects[index].span.clone(),
            ty,
            kind: ExprKind::Variable(version),
        };
        let bit_count = TypedExpr {
            id: format!("{}.population-count", subjects[0].id),
            span: clauses[1].body.span.clone(),
            ty: Type::Integer,
            kind: ExprKind::BitPopulation(Box::new(variable_value(0, *input_version, *input))),
        };
        self.record_capability(Capability::BIT_SEGMENTS, "bit population count");
        self.record_capability(Capability::BIT_POPULATION_COUNT, "one-bit population fold");
        self.record_capability(Capability::INTEGER_ARITHMETIC, "bit population accumulator");
        Some((
            Type::Integer,
            ExprKind::IntegerBinary(
                BinaryOp::Add,
                Box::new(variable_value(1, *accumulator_version, Type::Integer)),
                Box::new(bit_count),
            ),
        ))
    }
}

// Recognize just the two exhaustive clauses of a sum over unsigned bits.
// Variable versions establish that no argument, result, or effect is dropped.
fn population_clauses(function: &FunctionId, clauses: &[Clause]) -> bool {
    let [empty, step] = clauses else { return false };
    let [empty_input, empty_accumulator] = empty.patterns.as_slice() else {
        return false;
    };
    let [step_input, accumulator] = step.patterns.as_slice() else {
        return false;
    };
    if !empty.guards.is_empty()
        || !step.guards.is_empty()
        || !matches!(&empty_input.node, PatternNode::Segments { segments } if segments.is_empty())
        || binding(empty_accumulator).is_none_or(|version| variable(&empty.body) != Some(version))
    {
        return false;
    }
    let PatternNode::Segments { segments } = &step_input.node else {
        return false;
    };
    let [
        BitSegment::Integer {
            size: NumericBitSize::Fixed { width: 1 },
            signed: false,
            pattern: head,
            ..
        },
        BitSegment::Slice {
            size: None,
            unit: 1,
            pattern: rest,
            ..
        },
    ] = segments.as_slice()
    else {
        return false;
    };
    let (Some(head), Some(rest), Some(accumulator)) =
        (binding(head), binding(rest), binding(accumulator))
    else {
        return false;
    };
    if head == rest || head == accumulator || rest == accumulator {
        return false;
    }
    let Node::Call {
        module: None,
        name,
        args,
    } = &step.body.node
    else {
        return false;
    };
    let [tail, update] = args.as_slice() else {
        return false;
    };
    if *name != function.name || variable(tail) != Some(rest) {
        return false;
    }
    let Node::Call {
        module: Some(module),
        name,
        args,
    } = &update.node
    else {
        return false;
    };
    let [left, right] = args.as_slice() else {
        return false;
    };
    if module != "erlang" || name != "+" {
        return false;
    }
    matches!((variable(left), variable(right)),
        (Some(left), Some(right))
            if (left == accumulator && right == head) || (left == head && right == accumulator))
}

fn binding(pattern: &Pattern) -> Option<u32> {
    match pattern.node {
        PatternNode::Variable { version } => version,
        _ => None,
    }
}

fn variable(expression: &Expr) -> Option<u32> {
    match expression.node {
        Node::Variable { version } => Some(version),
        _ => None,
    }
}
