// The compiler already reported the missing target capability. Keep the
// typed handle and use the existing pattern with ordinary match options.
impl RegexProgram {
    pub(super) fn jit(&mut self) -> Result<(), RuntimeError> {
        Ok(())
    }

    pub(super) fn inspect_jit(&self) -> String {
        format!("#ExNative.Regex<{}>", self.inspect())
    }
}
