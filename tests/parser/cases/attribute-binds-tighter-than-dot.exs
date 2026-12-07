# Accepted: `@` binds tighter than `.`, so after a capture placeholder or a
# nullary range the access applies to the attribute (`@&1.x` is `(@&1).x`).
@&1.x
@ ... .x
@ .. .x
@&1[0]
