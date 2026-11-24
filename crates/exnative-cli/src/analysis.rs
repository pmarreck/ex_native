use crate::diagnostic::{Diagnostic, Span};
use crate::wire::{Expr, Function, Node};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FunctionId {
    pub module: String,
    pub name: String,
    pub arity: usize,
}

impl FunctionId {
    pub fn new(module: &str, name: &str, arity: usize) -> Self {
        Self {
            module: module.into(),
            name: name.into(),
            arity,
        }
    }
}

impl fmt::Display for FunctionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}/{}", self.module, self.name, self.arity)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Type {
    Binary,
    Atom,
    Integer,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Adapter {
    Puts,
}

impl Adapter {
    fn from_call(id: &FunctionId) -> Option<Self> {
        match (id.module.as_str(), id.name.as_str(), id.arity) {
            ("IO", "puts", 1) => Some(Self::Puts),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Puts => "IO.puts/1",
        }
    }

    pub fn capability(self) -> &'static str {
        match self {
            Self::Puts => "stdout",
        }
    }
}

pub struct Program {
    pub entry: FunctionId,
    pub functions: BTreeMap<FunctionId, LoweredFunction>,
    pub reachability: Reachability,
}

#[derive(Serialize)]
pub struct Reachability {
    pub adapter_registry: u8,
    pub entry: String,
    pub functions: BTreeMap<String, Vec<String>>,
    pub excluded_functions: Vec<String>,
    pub adapters: BTreeMap<String, Vec<String>>,
    pub capabilities: BTreeMap<String, Vec<String>>,
    pub dependencies: Vec<String>,
}

pub struct LoweredFunction {
    pub span: Span,
    pub params: Vec<(u32, Type)>,
    pub body: TypedExpr,
}

pub struct TypedExpr {
    pub id: String,
    pub span: Span,
    pub ty: Type,
    pub kind: ExprKind,
}

pub enum ExprKind {
    Binary(Vec<u8>),
    Atom(String),
    Integer(i64),
    Variable(u32),
    Block(Vec<TypedExpr>),
    Call(FunctionId, Vec<TypedExpr>),
    Adapt(Adapter, Box<TypedExpr>),
}

pub fn analyze(definitions: &[Function], entry: FunctionId) -> Result<Program, Diagnostic> {
    let mut functions = BTreeMap::new();
    for function in definitions {
        let id = FunctionId::new(&function.module, &function.name, function.arity);
        if functions.insert(id.clone(), function).is_some() {
            return Err(Diagnostic::error(
                "EXN-INTERNAL",
                format!("duplicate definition {id}"),
            ));
        }
    }

    let mut analyzer = Analyzer {
        definitions: &functions,
        lowered: BTreeMap::new(),
        stack: Vec::new(),
        reachability: Reachability {
            adapter_registry: 1,
            entry: entry.to_string(),
            functions: BTreeMap::new(),
            excluded_functions: Vec::new(),
            adapters: BTreeMap::new(),
            capabilities: BTreeMap::new(),
            dependencies: Vec::new(),
        },
    };
    let function = functions
        .get(&entry)
        .filter(|function| function.public)
        .ok_or_else(|| {
            Diagnostic::error("EXN-ENTRY", format!("public entry {entry} is missing"))
        })?;
    analyzer.visit(&entry, &[], &function.span)?;
    analyzer.reachability.excluded_functions = functions
        .keys()
        .filter(|id| !analyzer.lowered.contains_key(*id))
        .map(ToString::to_string)
        .collect();
    Ok(Program {
        entry,
        functions: analyzer.lowered,
        reachability: analyzer.reachability,
    })
}

struct Analyzer<'a> {
    definitions: &'a BTreeMap<FunctionId, &'a Function>,
    lowered: BTreeMap<FunctionId, LoweredFunction>,
    stack: Vec<FunctionId>,
    reachability: Reachability,
}

impl Analyzer<'_> {
    fn path(&self, end: &str) -> Vec<String> {
        self.stack
            .iter()
            .map(ToString::to_string)
            .chain([end.to_owned()])
            .collect()
    }

    fn reject(&self, code: &str, message: impl Into<String>, span: &Span) -> Diagnostic {
        let mut diagnostic = Diagnostic::error(code, message).at(span);
        diagnostic.path = self.stack.iter().map(ToString::to_string).collect();
        diagnostic
    }

    fn visit(&mut self, id: &FunctionId, args: &[Type], call: &Span) -> Result<Type, Diagnostic> {
        if let Some(lowered) = self.lowered.get(id) {
            if lowered.params.iter().map(|(_, ty)| ty).eq(args) {
                return Ok(lowered.body.ty);
            }
            return Err(self.reject(
                "EXN-TYPE",
                format!("{id} is called with more than one native argument signature"),
                call,
            ));
        }
        if self.stack.contains(id) {
            return Err(self.reject(
                "EXN-RECURSION",
                format!("native recursion through {id} requires tail-call lowering"),
                call,
            ));
        }
        if self.stack.len() == 128 {
            return Err(self.reject(
                "EXN-LIMIT",
                "distinct nested call limit of 128 exceeded",
                call,
            ));
        }
        let definitions = self.definitions;
        let function = definitions[id];
        self.reachability
            .functions
            .insert(id.to_string(), self.path(&id.to_string()));
        self.stack.push(id.clone());
        let implementation = function.implementation.as_ref().ok_or_else(|| {
            self.reject(
                "EXN-CLAUSES",
                format!("{id} needs multiple clauses, guards, or pattern arguments"),
                &function.span,
            )
        })?;
        if implementation.params.len() != args.len() {
            return Err(self.reject(
                "EXN-INTERNAL",
                format!("invalid parameter count in {id}"),
                &function.span,
            ));
        }
        let params: Vec<_> = implementation
            .params
            .iter()
            .copied()
            .zip(args.iter().copied())
            .collect();
        let body = self.expression(&implementation.body, id, &params)?;
        let ty = body.ty;
        self.stack.pop();
        self.lowered.insert(
            id.clone(),
            LoweredFunction {
                span: function.span.clone(),
                params,
                body,
            },
        );
        Ok(ty)
    }

    fn expression(
        &mut self,
        expr: &Expr,
        caller: &FunctionId,
        params: &[(u32, Type)],
    ) -> Result<TypedExpr, Diagnostic> {
        let unsupported = |description: &str| {
            self.reject(
                "EXN-UNSUPPORTED",
                format!("{description} has no native lowering in this milestone"),
                &expr.span,
            )
        };
        let (ty, kind) = match &expr.node {
            Node::Atom { value } => (Type::Atom, ExprKind::Atom(value.clone())),
            Node::Integer { decimal } => {
                let value = decimal
                    .parse()
                    .map_err(|_| unsupported("arbitrary-precision integer"))?;
                (Type::Integer, ExprKind::Integer(value))
            }
            Node::Binary { hex } => {
                let data = decode_hex(hex).ok_or_else(|| {
                    self.reject(
                        "EXN-INTERNAL",
                        "invalid binary literal from the frontend",
                        &expr.span,
                    )
                })?;
                if std::str::from_utf8(&data).is_err() {
                    return Err(unsupported("non-UTF-8 binary"));
                }
                (Type::Binary, ExprKind::Binary(data))
            }
            Node::Variable { version } => {
                let ty = params
                    .iter()
                    .find_map(|(binding, ty)| (binding == version).then_some(*ty))
                    .ok_or_else(|| unsupported("local binding"))?;
                (ty, ExprKind::Variable(*version))
            }
            Node::Block { items } => {
                let items = items
                    .iter()
                    .map(|item| self.expression(item, caller, params))
                    .collect::<Result<Vec<_>, _>>()?;
                let ty = items.last().map_or(Type::Atom, |item| item.ty);
                (ty, ExprKind::Block(items))
            }
            Node::Call { module, name, args } => {
                return self.call(expr, caller, params, module.as_deref(), name, args);
            }
            Node::List { items, tail } => {
                let form = if tail.is_some() {
                    "improper list"
                } else {
                    "list or charlist"
                };
                return Err(unsupported(&format!("{form} ({} elements)", items.len())));
            }
            Node::Tuple { items } => {
                return Err(unsupported(&format!("tuple of arity {}", items.len())));
            }
            Node::Float { bits } => return Err(unsupported(&format!("float literal (0x{bits})"))),
            Node::Bitstring { bit_length, hex } => {
                return Err(unsupported(&format!(
                    "{bit_length}-bit bitstring ({} storage bytes)",
                    hex.len() / 2
                )));
            }
            Node::Unsupported { description } => {
                if description.starts_with("special form receive/") {
                    return Err(self.actor_error("receive", &expr.span));
                }
                return Err(unsupported(description));
            }
        };
        Ok(TypedExpr {
            id: expr.id.clone(),
            span: expr.span.clone(),
            ty,
            kind,
        })
    }

    fn call(
        &mut self,
        expr: &Expr,
        caller: &FunctionId,
        params: &[(u32, Type)],
        module: Option<&str>,
        name: &str,
        args: &[Expr],
    ) -> Result<TypedExpr, Diagnostic> {
        let id = FunctionId::new(module.unwrap_or(&caller.module), name, args.len());
        let definition = self.definitions.get(&id);
        let adapter = if definition.is_none() {
            Adapter::from_call(&id)
        } else {
            None
        };
        if let Some(function) = definition {
            if module.is_some() && !function.public {
                return Err(self.reject("EXN-CALL", format!("{id} is private"), &expr.span));
            }
        } else if adapter.is_none() {
            return Err(if is_actor_operation(&id) {
                self.actor_error(&id.to_string(), &expr.span)
            } else {
                self.reject(
                    "EXN-CALL",
                    format!("no native definition or adapter for {id}"),
                    &expr.span,
                )
            });
        }
        let mut args = args
            .iter()
            .map(|arg| self.expression(arg, caller, params))
            .collect::<Result<Vec<_>, _>>()?;
        let (ty, kind) = match adapter {
            Some(adapter @ Adapter::Puts) => {
                let path = self.path(adapter.name());
                self.reachability
                    .adapters
                    .entry(adapter.name().to_owned())
                    .or_insert_with(|| path.clone());
                self.reachability
                    .capabilities
                    .entry(adapter.capability().to_owned())
                    .or_insert_with(|| {
                        path.into_iter()
                            .chain([adapter.capability().to_owned()])
                            .collect()
                    });
                (
                    Type::Atom,
                    ExprKind::Adapt(adapter, Box::new(args.remove(0))),
                )
            }
            None => {
                let types: Vec<_> = args.iter().map(|arg| arg.ty).collect();
                (
                    self.visit(&id, &types, &expr.span)?,
                    ExprKind::Call(id, args),
                )
            }
        };
        Ok(TypedExpr {
            id: expr.id.clone(),
            span: expr.span.clone(),
            ty,
            kind,
        })
    }

    fn actor_error(&self, operation: &str, span: &Span) -> Diagnostic {
        let mut error = self.reject(
            "EXN-TARGET",
            format!("{operation} requires the actor target"),
            span,
        );
        error.path = self.path(operation);
        error.path.push("actors".into());
        error
    }
}

fn is_actor_operation(id: &FunctionId) -> bool {
    match id.module.as_str() {
        "erlang" | "Kernel" => matches!(
            id.name.as_str(),
            "spawn" | "spawn_link" | "spawn_monitor" | "send" | "self" | "make_ref"
        ),
        "Process" | "Supervisor" => true,
        _ => false,
    }
}

fn decode_hex(encoded: &str) -> Option<Vec<u8>> {
    if !encoded.is_ascii() || !encoded.len().is_multiple_of(2) {
        return None;
    }
    (0..encoded.len())
        .step_by(2)
        .map(|offset| u8::from_str_radix(&encoded[offset..offset + 2], 16).ok())
        .collect()
}

pub fn puts_types(program: &Program) -> BTreeSet<Type> {
    fn gather(expr: &TypedExpr, types: &mut BTreeSet<Type>) {
        match &expr.kind {
            ExprKind::Adapt(Adapter::Puts, value) => {
                types.insert(value.ty);
                gather(value, types);
            }
            ExprKind::Call(_, children) | ExprKind::Block(children) => {
                for child in children {
                    gather(child, types);
                }
            }
            ExprKind::Binary(_)
            | ExprKind::Atom(_)
            | ExprKind::Integer(_)
            | ExprKind::Variable(_) => {}
        }
    }
    let mut types = BTreeSet::new();
    for function in program.functions.values() {
        gather(&function.body, &mut types);
    }
    types
}
