# Accepted: a map pair whose value is a call with a do block, with a key
# that is one too (assoc_expr -> unmatched_expr assoc_op_eol
# unmatched_expr) or a plain expression (assoc_expr -> matched_expr
# assoc_op_eol unmatched_expr).
%{if a do b end => if c do d end}
%{a => if c do d end}
