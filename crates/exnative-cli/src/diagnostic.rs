use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub end_line: Option<u32>,
    pub end_column: Option<u32>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Diagnostic {
    pub code: String,
    pub severity: String,
    pub message: String,
    pub span: Option<Span>,
    pub path: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<Related>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Related {
    span: Span,
    message: String,
}

impl Diagnostic {
    pub fn error(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            severity: "error".into(),
            message: message.into(),
            span: None,
            path: Vec::new(),
            related: Vec::new(),
        }
    }

    pub fn at(mut self, span: &Span) -> Self {
        self.span = Some(span.clone());
        self
    }

    pub fn related_at(mut self, span: &Span, message: impl Into<String>) -> Self {
        self.related.push(Related {
            span: span.clone(),
            message: message.into(),
        });
        self
    }

    pub fn print(&self, json: bool) {
        if json {
            match serde_json::to_string(self) {
                Ok(line) => eprintln!("{line}"),
                Err(error) => eprintln!("error[EXN-INTERNAL]: cannot encode diagnostic: {error}"),
            }
        } else {
            eprintln!("{}[{}]: {}", self.severity, self.code, self.message);
            if let Some(span) = &self.span {
                eprintln!("  --> {}:{}:{}", span.file, span.line, span.column);
            }
            for Related { span, message } in &self.related {
                eprintln!("  = {}:{}:{} {message}", span.file, span.line, span.column);
            }
            if !self.path.is_empty() {
                eprintln!("  = reachable through {}", self.path.join(" -> "));
            }
        }
    }
}
