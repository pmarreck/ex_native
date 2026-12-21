// Stream.resource exposes three closures. The compiler already specializes
// their calls. Keep the stream and state in Wasm locals for those calls.
use super::{Body, Op, TypedExpr};

impl Body<'_> {
    pub(super) fn take(
        &mut self,
        stream: &TypedExpr,
        bound: &TypedExpr,
        callbacks: &[TypedExpr; 3],
    ) -> Result<(), String> {
        let [start, next, cleanup] = callbacks;
        self.emit(stream)?;
        let resource = self.store();
        self.emit(bound)?;
        self.apply(0, Op::StartTake);
        self.code.extend([0x04, 0x40]); // if the bound is nonzero
        let outer = self.resource.replace((resource, None));
        self.emit(start)?;
        let state = self.store();
        self.resource = Some((resource, Some(state)));
        self.code.extend([0x03, 0x40]); // loop
        self.emit(next)?;
        let batch = self.store();
        self.ins(0x20, batch);
        self.apply(1, Op::Item);
        self.ins(0x21, state);
        self.ins(0x20, batch);
        self.apply(0, Op::Item);
        self.apply(0, Op::TakeBatch);
        if self.collect {
            // The continuation flag stays on the operand stack. The state
            // is the only loop-carried handle created inside this take.
            self.ins(0x20, state);
            self.apply(0, Op::KeepState);
            self.ins(0x21, state);
        }
        self.code.extend([0x0d, 0, 0x0b]); // continue or fall through
        self.emit(cleanup)?;
        self.code.extend([0x1a, 0x0b]); // discard cleanup result, end if
        self.resource = outer;
        self.constant(0, 0, Op::FinishTake);
        Ok(())
    }
}
