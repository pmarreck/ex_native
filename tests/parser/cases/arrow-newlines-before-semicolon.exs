# Newlines after `->` count before a `;`, even when an operator that
# continues a line follows it.
(
; ->
; ..
-> ; )
fn
->

; .. ; -> ; -> end
