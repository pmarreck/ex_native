mod abi;
mod instructions;
mod link;
mod resource;
use super::*;
use crate::analysis::{BitPartKind, BitWidth, FloatOp, MatchCheck, RegexCall};
use crate::analysis::{ResourceMode, StreamOperation};
use crate::inspect_modes::{DEFAULT_INSPECT_LIMIT, DEFAULT_INSPECT_PRINTABLE_LIMIT, InspectModes};
use crate::int_checked::{BinaryOp, Unary};
use abi::Op;
use link::{Link, uint};
include!("names.rs");

pub(super) fn emit(program: &Program, dir: &Path) -> io::Result<()> {
    if std::env::var_os("EXN_BROWSER").is_none() {
        return Ok(());
    }
    match compile(program) {
        Ok(bytes) => fs::write(dir.join("program.wasm"), bytes),
        Err(message) => fs::write(dir.join("wasm-error.txt"), message),
    }
}

fn compile(program: &Program) -> Result<Vec<u8>, String> {
    if program.entry.arity != 0 || program.prelude.is_some() {
        return Err("The browser requires main/0 without a prelude".into());
    }
    let promote = match std::env::var("EXN_BROWSER_INTEGERS").as_deref() {
        Ok("checked") => false,
        Ok("promote") | Err(std::env::VarError::NotPresent) => true,
        _ => return Err("EXN_BROWSER_INTEGERS must be promote or checked".into()),
    };
    // Bake the policy into the program. Zero omits collection points.
    let interval = match std::env::var("EXN_BROWSER_GC").as_deref() {
        Ok("adaptive") | Err(std::env::VarError::NotPresent) => 2048,
        Ok("compact") => 128,
        Ok("arena") => 0,
        _ => return Err("EXN_BROWSER_GC must be adaptive, compact or arena".into()),
    };
    let link = Link::load(program, promote);
    let functions: BTreeMap<_, _> = program
        .functions
        .keys()
        .cloned()
        .zip(link.first..)
        .collect();
    let mut bodies = vec![];
    for f in program.functions.values() {
        let mut b = Body {
            link: &link,
            functions: &functions,
            code: vec![],
            collect: interval != 0,
            locals: 0,
            vars: BTreeMap::new(),
            subjects: vec![],
            resource: None,
        };
        // On return_call, the old frame is gone. Only the argument
        // tuple crosses the transfer. Refresh it before reading any fields.
        b.ins(0x20, 0);
        b.apply(interval, Op::Tick);
        b.ins(0x21, 0);
        for (i, (id, _)) in f.params.iter().enumerate() {
            b.ins(0x20, 0);
            b.apply(i as i32, Op::Item);
            b.bind(*id);
        }
        b.emit(&f.body)?;
        let mut body = vec![1];
        uint(&mut body, b.locals);
        body.push(0x7f);
        body.extend(b.code);
        body.push(0x0b);
        bodies.push(body)
    }
    Ok(link.finish(bodies, functions[&program.entry]))
}

struct Body<'a> {
    link: &'a Link,
    functions: &'a BTreeMap<FunctionId, u32>,
    code: Vec<u8>,
    collect: bool,
    locals: u32,
    vars: BTreeMap<u32, u32>,
    subjects: Vec<u32>,
    resource: Option<(u32, Option<u32>)>,
}
impl Body<'_> {
    fn collection(&mut self, items: &[TypedExpr], op: Op) -> Result<(), String> {
        self.constant(0, 0, op);
        for item in items {
            self.emit(item)?;
            self.op(Op::Append)
        }
        Ok(())
    }
    fn binary(&mut self, a: &TypedExpr, b: &TypedExpr, op: Op) -> Result<(), String> {
        self.emit(a)?;
        self.emit(b)?;
        self.op(op);
        Ok(())
    }
    fn test(&mut self, v: &TypedExpr) -> Result<(), String> {
        self.emit(v)?;
        self.apply(0, Op::Truth);
        Ok(())
    }
    fn emit(&mut self, x: &TypedExpr) -> Result<(), String> {
        use ExprKind as K;
        let unsupported = || {
            format!(
                "Line {}: the browser Wasm backend does not yet support this {} operation ({}).",
                x.span.line,
                name(&x.kind),
                x.id
            )
        };
        match &x.kind {
            K::LargeInteger(decimal) => {
                self.literal(decimal.as_bytes(), Op::Binary)?;
                self.apply(0, Op::Parse);
            }
            K::Integer(v) => self.constant(*v as i32, (*v >> 32) as i32, Op::Int),
            K::Float(v) => self.constant(*v as i32, (*v >> 32) as i32, Op::Float),
            K::Atom(s) => self.literal(s.as_bytes(), Op::Atom)?,
            K::Binary(s) => self.literal(s, Op::Binary)?,
            K::Argv => self.constant(0, 0, Op::Args),
            K::Variable(id) => self.ins(0x20, *self.vars.get(id).ok_or_else(unsupported)?),
            K::List { items, tail: None } => self.collection(items, Op::List)?,
            K::Tuple(items) => self.collection(items, Op::Tuple)?,
            K::ResourceConsume {
                operation: StreamOperation::Take,
                mode: ResourceMode::Resource,
                stream,
                bound,
                callbacks,
                ..
            } => self.take(stream, bound, callbacks)?,
            K::StreamField(i) => {
                self.ins(0x20, self.resource.ok_or_else(unsupported)?.0);
                self.apply(*i as i32, Op::Item);
            }
            K::ForItem { .. } => {
                self.ins(
                    0x20,
                    self.resource
                        .and_then(|(_, state)| state)
                        .ok_or_else(unsupported)?,
                );
            }
            K::Join {
                items,
                separator,
                conversion,
            } => {
                if let Some((_, convert)) = conversion
                    && !matches!(&convert.kind, K::StringChars(v) if matches!(v.kind, K::ForItem {..}))
                {
                    return Err(unsupported());
                }
                self.binary(items, separator, Op::JoinList)?;
            }
            K::ListAccess(access, v) => {
                self.emit(v)?;
                match access {
                    ListAccess::Head => self.apply(0, Op::Item),
                    ListAccess::Tail => self.apply(1, Op::Rest),
                }
            }
            K::Project {
                value,
                projection: Projection::TupleElement(i),
            } => {
                self.emit(value)?;
                self.apply(*i as i32, Op::Item)
            }
            K::TailCall { target, args, .. } | K::Call(target, args) => {
                self.collection(args, Op::Tuple)?;
                let index = *self.functions.get(target).ok_or_else(unsupported)?;
                if matches!(x.kind, K::TailCall { .. }) {
                    self.ins(0x12, index);
                } else {
                    // Protect all caller temporaries, including partially
                    // built containers and pending Wasm stack operands.
                    if self.collect {
                        self.apply(0, Op::Enter);
                    }
                    self.ins(0x10, index);
                    if self.collect {
                        self.apply(0, Op::Leave);
                    }
                }
            }
            K::Puts(v, channel, newline) => {
                self.emit(v)?;
                self.apply(
                    i32::from(*newline) + 2 * i32::from(matches!(channel, OutputChannel::Stderr)),
                    Op::Print,
                )
            }
            K::InspectScalar(v) => {
                self.emit(v)?;
                self.apply(0, Op::Inspect)
            }
            K::InspectValue {
                limit: DEFAULT_INSPECT_LIMIT,
                printable_limit: DEFAULT_INSPECT_PRINTABLE_LIMIT,
                modes,
                colors,
                value: v,
                custom: None,
                ..
            } if *modes == InspectModes::default() && colors.is_empty() => {
                self.emit(v)?;
                self.apply(0, Op::Inspect)
            }
            K::StringChars(v) => {
                self.emit(v)?;
                self.apply(0, Op::Stringify)
            }
            K::BitBuild(parts) => {
                self.literal(&[], Op::Binary)?;
                for part in parts {
                    if !matches!(part.kind, BitPartKind::Slice(BitWidth::Remaining(_))) {
                        return Err(unsupported());
                    }
                    self.emit(&part.value)?;
                    self.op(Op::Join)
                }
            }
            K::IntegerRadix {
                operation,
                value,
                radix: None,
            } => {
                self.emit(value)?;
                self.apply(
                    0,
                    match operation {
                        RadixOp::Parse => Op::Parse,
                        RadixOp::Format => Op::Format,
                        _ => return Err(unsupported()),
                    },
                )
            }
            K::BooleanNot(v) => {
                self.emit(v)?;
                self.apply(0, Op::Not)
            }
            K::IntegerUnary(op, v) | K::FloatUnary(op, v) => {
                self.emit(v)?;
                match op {
                    Unary::Plus => (),
                    Unary::Negate => self.apply(0, Op::Neg),
                    Unary::Abs => self.apply(0, Op::Abs),
                    _ => return Err(unsupported()),
                }
            }
            K::Math(call, args) if args.len() == 1 => {
                let op = match call.function {
                    "sqrt" => Op::Sqrt,
                    "sin" => Op::Sin,
                    "cos" => Op::Cos,
                    _ => return Err(unsupported()),
                };
                self.emit(&args[0])?;
                self.apply(0, op)
            }
            K::IntegerBinary(op, a, b) => self.binary(
                a,
                b,
                match op {
                    BinaryOp::Add => Op::Add,
                    BinaryOp::Subtract => Op::Sub,
                    BinaryOp::Multiply => Op::Mul,
                    BinaryOp::Divide => Op::Div,
                    BinaryOp::Remainder => Op::Rem,
                    _ => return Err(unsupported()),
                },
            )?,
            K::FloatBinary(op, a, b) => self.binary(
                a,
                b,
                match op {
                    FloatOp::Add => Op::Add,
                    FloatOp::Subtract => Op::Sub,
                    FloatOp::Multiply => Op::Mul,
                    FloatOp::Divide => Op::Ratio,
                },
            )?,
            K::Compare(op, a, b) => self.binary(
                a,
                b,
                match op {
                    Comparison::Equal => Op::Eq,
                    Comparison::NotEqual => Op::Ne,
                    Comparison::ExactEqual => Op::StrictEq,
                    Comparison::ExactNotEqual => Op::StrictNe,
                    Comparison::Less => Op::Lt,
                    Comparison::LessEqual => Op::Le,
                    Comparison::Greater => Op::Gt,
                    Comparison::GreaterEqual => Op::Ge,
                },
            )?,
            K::Block(items) if !items.is_empty() => {
                for (i, v) in items.iter().enumerate() {
                    if i > 0 {
                        self.code.push(0x1a)
                    }
                    self.emit(v)?
                }
            }
            K::CaseValue { subject, steps } => {
                self.ins(0x20, *self.subjects.get(*subject).ok_or_else(unsupported)?);
                for step in steps {
                    match step {
                        MatchStep::ListItem { index, .. }
                        | MatchStep::ListField { index, .. }
                        | MatchStep::Field(index) => self.apply(*index as i32, Op::Item),
                        MatchStep::ListTail { prefix } => self.apply(*prefix as i32, Op::Rest),
                        _ => return Err(unsupported()),
                    }
                }
            }
            K::Case {
                subjects, clauses, ..
            } => {
                let mut inputs = vec![];
                for subject in subjects {
                    self.emit(subject)?;
                    inputs.push(self.store())
                }
                let previous = std::mem::replace(&mut self.subjects, inputs);
                let vars = self.vars.clone();
                // A failed check leaves its clause. A successful body leaves
                // the surrounding block with its result on the operand stack.
                self.code.extend([0x02, 0x7f]);
                for clause in clauses {
                    self.code.extend([0x02, 0x40]);
                    for check in &clause.checks {
                        match check {
                            MatchCheck::Predicate(v) => self.test(v)?,
                            MatchCheck::ListPrefix {
                                value, len, exact, ..
                            }
                            | MatchCheck::ListFields {
                                value, len, exact, ..
                            } => {
                                self.emit(value)?;
                                self.apply(
                                    *len as i32,
                                    if *exact {
                                        Op::ExactLength
                                    } else {
                                        Op::MinLength
                                    },
                                )
                            }
                            _ => return Err(unsupported()),
                        }
                        self.code.extend([0x45, 0x0d, 0]);
                    }
                    for (id, value) in &clause.bindings {
                        self.emit(value)?;
                        self.bind(*id)
                    }
                    if !clause.guards.is_empty() {
                        // Repeated "when" introduces alternatives. Only true
                        // succeeds. Guard exceptions must count as failures,
                        // so decline operations that could raise for now.
                        self.code.extend([0x02, 0x40]);
                        for guard in &clause.guards {
                            if !guard_supported(guard) {
                                return Err(format!(
                                    "Line {}: unsupported browser guard ({})",
                                    guard.span.line,
                                    name(&guard.kind)
                                ));
                            }
                            self.emit(guard)?;
                            self.literal(b"true", Op::Atom)?;
                            self.op(Op::StrictEq);
                            self.apply(0, Op::Truth);
                            self.code.extend([0x0d, 0]);
                        }
                        self.code.extend([0x0c, 1, 0x0b]);
                    }
                    self.emit(&clause.body)?;
                    self.code.extend([0x0c, 1, 0x0b]);
                    self.vars.clone_from(&vars)
                }
                self.constant(0, 0, Op::Fail);
                self.code.push(0x0b);
                self.subjects = previous;
            }
            K::Regex {
                left,
                right,
                call,
                run: None,
            } if matches!(
                call,
                RegexCall::RegexFirst | RegexCall::Operator | RegexCall::StringFirst
            ) =>
            {
                let (regex, text) = if call.regex_first() {
                    (left, right)
                } else {
                    (right, left)
                };
                let K::Project { value, .. } = &regex.kind else {
                    return Err(unsupported());
                };
                let K::Struct(fields) = &value.kind else {
                    return Err(unsupported());
                };
                let mut pattern = None;
                for (_, field) in fields {
                    match &field.kind {
                        K::RegexProgram {
                            source, options, ..
                        } if pattern.is_none() => {
                            let mut prefix = String::new();
                            for (option, flag) in [
                                (RegexOption::Unicode, "(*UTF)"),
                                (RegexOption::Ucp, "(*UCP)"),
                                (RegexOption::Caseless, "(?i)"),
                                (RegexOption::Multiline, "(?m)"),
                                (RegexOption::Dotall, "(?s)"),
                                (RegexOption::Extended, "(?x)"),
                                (RegexOption::Ungreedy, "(?U)"),
                            ] {
                                if options.iter().any(|v| v.atom_name() == option.atom_name()) {
                                    prefix.push_str(flag)
                                }
                            }
                            if options.iter().any(|v| {
                                matches!(
                                    v,
                                    RegexOption::Firstline
                                        | RegexOption::NewlineAnyCrlf
                                        | RegexOption::Dupnames
                                )
                            }) {
                                return Err(unsupported());
                            }
                            let mut data = prefix.into_bytes();
                            data.extend(source);
                            pattern = Some(data)
                        }
                        K::Binary(_) => (),
                        K::List { items, tail: None }
                            if items.iter().all(|v| matches!(v.kind, K::Atom(_))) => {}
                        _ => return Err(unsupported()),
                    }
                }
                self.literal(&pattern.ok_or_else(unsupported)?, Op::Binary)?;
                self.emit(text)?;
                self.op(Op::Match)
            }
            _ => return Err(unsupported()),
        }
        Ok(())
    }
}

fn guard_supported(x: &TypedExpr) -> bool {
    use ExprKind as K;
    match &x.kind {
        K::Variable(_)
        | K::Integer(_)
        | K::LargeInteger(_)
        | K::Float(_)
        | K::Atom(_)
        | K::Binary(_) => true,
        K::IntegerBinary(BinaryOp::Add | BinaryOp::Subtract | BinaryOp::Multiply, l, r)
            if l.ty.is_integer() && r.ty.is_integer() =>
        {
            guard_supported(l) && guard_supported(r)
        }
        K::Compare(_, l, r) => guard_supported(l) && guard_supported(r),
        _ => false,
    }
}
