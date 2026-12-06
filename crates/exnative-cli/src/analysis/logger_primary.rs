use super::{Analyzer, EnvKey, ExprKind, Type, TypedExpr, persistent_term};
use crate::diagnostic::{Diagnostic, Span};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Op {
    Read,
    Write,
    Transaction,
    ReadModuleLevels,
    WriteModuleLevels,
    ReadHandlers,
    WriteHandlers,
}

impl Op {
    pub fn resolve(name: &str) -> Option<Self> {
        Some(match name {
            "logger_primary_read" => Self::Read,
            "logger_primary_write" => Self::Write,
            "logger_primary_transaction" => Self::Transaction,
            "logger_module_levels_read" => Self::ReadModuleLevels,
            "logger_module_levels_write" => Self::WriteModuleLevels,
            "logger_handlers_read" => Self::ReadHandlers,
            "logger_handlers_write" => Self::WriteHandlers,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Read => "exnative_bif.logger_primary_read/1",
            Self::Write => "exnative_bif.logger_primary_write/1",
            Self::Transaction => "exnative_bif.logger_primary_transaction/1",
            Self::ReadModuleLevels => "exnative_bif.logger_module_levels_read/1",
            Self::WriteModuleLevels => "exnative_bif.logger_module_levels_write/1",
            Self::ReadHandlers => "exnative_bif.logger_handlers_read/1",
            Self::WriteHandlers => "exnative_bif.logger_handlers_write/1",
        }
    }
}

impl Analyzer<'_> {
    pub(super) fn lower_logger_primary(
        &mut self,
        op: Op,
        arguments: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let source = &self
            .stack
            .last()
            .expect("lowering logger configuration")
            .source;
        let owner = match op {
            Op::ReadHandlers | Op::WriteHandlers => "ExNative.Native.LoggerHandlerController",
            _ => "logger",
        };
        if source.module != owner || !self.definitions[source].native_helper {
            return Err(self.reject(
                "EXN-CALL",
                format!(
                    "{} is private to the native Logger implementation",
                    op.name()
                ),
                span,
            ));
        }
        let argument = arguments
            .into_iter()
            .next()
            .expect("resolved logger primary arity");
        match op {
            Op::Read => self.lower_shared_term(
                EnvKey::LoggerPrimary,
                persistent_term::Op::GetDefault,
                Some(argument),
                span,
            ),
            Op::Write => self.lower_shared_term(
                EnvKey::LoggerPrimary,
                persistent_term::Op::Put,
                Some(argument),
                span,
            ),
            Op::Transaction => self.logger_primary_transaction(argument, span),
            Op::ReadModuleLevels => self.lower_shared_term(
                EnvKey::LoggerModuleLevels,
                persistent_term::Op::GetDefault,
                Some(argument),
                span,
            ),
            Op::WriteModuleLevels => self.lower_shared_term(
                EnvKey::LoggerModuleLevels,
                persistent_term::Op::Put,
                Some(argument),
                span,
            ),
            Op::ReadHandlers => self.lower_shared_term(
                EnvKey::LoggerHandlers,
                persistent_term::Op::GetDefault,
                Some(argument),
                span,
            ),
            Op::WriteHandlers => self.lower_shared_term(
                EnvKey::LoggerHandlers,
                persistent_term::Op::Put,
                Some(argument),
                span,
            ),
        }
    }

    fn logger_primary_transaction(
        &mut self,
        callback: TypedExpr,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        let arguments = TypedExpr {
            id: format!("{}.logger_config_args", callback.id),
            span: span.clone(),
            ty: self.shapes.list(None),
            kind: ExprKind::List {
                items: Vec::new(),
                tail: None,
            },
        };
        let (ty, kind) = self.apply_values(callback, arguments, span)?;
        let operation = TypedExpr {
            id: "logger_primary.transaction".into(),
            span: span.clone(),
            ty,
            kind,
        };
        Ok((ty, ExprKind::LoggerPrimaryTransaction(Box::new(operation))))
    }
}
