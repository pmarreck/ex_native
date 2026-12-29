//! The calls that send a file to a socket. A helper has looked at the name of
//! the file or at the options before.
use super::{Analyzer, ExprKind, FunctionId, Target, Type, TypedExpr};
use crate::analysis::Capability;
use crate::diagnostic::{Diagnostic, Span};

/// How a call names its file.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum SendFileSource {
    /// By a path, for all of it. The arguments are the path and the socket.
    Path,
    /// By a handle, with an offset and a length after the socket.
    Handle,
}

impl SendFileSource {
    pub fn name(self) -> &'static str {
        match self {
            Self::Path => "exnative_bif.send_file/2",
            Self::Handle => "exnative_bif.send_file/4",
        }
    }
}

pub struct SendFileCall {
    pub source: SendFileSource,
    pub args: Vec<TypedExpr>,
    pub success: Type,
    pub error: Type,
}

impl Analyzer<'_> {
    /// Checks the socket where the program is, before the helper runs.
    pub(super) fn send_file(
        &mut self,
        name: &'static str,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        if self.target != Target::Actor {
            return Err(self.actor_error(name, span));
        }
        self.socket_families(name, &args[1])?;
        let helper = FunctionId::new("ExNative.Native.SendFile", "sendfile", args.len());
        self.lower_call(helper, None, args, span)
    }

    pub(super) fn lower_send_file(
        &mut self,
        source: SendFileSource,
        args: Vec<TypedExpr>,
        span: &Span,
    ) -> Result<(Type, ExprKind), Diagnostic> {
        self.socket_families(source.name(), &args[1])?;
        // A file that no handle stands for is no error of the program's types.
        let is_sent = match source {
            SendFileSource::Path => args[0].ty.is_binary(),
            SendFileSource::Handle => {
                args[2..].iter().all(|number| number.ty.is_integer())
                    && (self.shapes.alternatives(&args[0].ty).iter())
                        .any(|&ty| self.is_raw_file(ty))
            }
        };
        if !is_sent {
            let helper = FunctionId::new("ExNative.Native.SendFile", "refuse", args.len());
            return self.lower_call(helper, None, args, span);
        }
        // Only a TCP socket takes a file, and its code also has the checks that
        // come before OTP finds out that another one does not.
        for capability in [Capability::TCP, Capability::ACTOR_CONTEXT] {
            self.record_capability(capability, source.name());
        }
        let success = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::Integer], "ok");
        let error = self
            .shapes
            .tagged_tuple(vec![Type::ATOM, Type::ATOM], "error");
        Ok((
            self.shapes.union([success, error]),
            ExprKind::SendFile(SendFileCall {
                source,
                args,
                success,
                error,
            }),
        ))
    }
}
