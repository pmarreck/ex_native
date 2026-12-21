/^pub enum ExprKind \{/ {active=1;print "fn name(kind: &ExprKind) -> &'static str {match kind {";next}
active && /^}/ {print "}}"; exit}
active && /^    [A-Z][a-zA-Z0-9_]*[ ({,]/{
    variant=$1; sub(/[(,{].*/,"",variant)
    spec=index($0,"(")==5+length(variant)?"(..)":index($0,"{")?"{..}":""
    print "ExprKind::"variant spec" => \""variant"\","
}
