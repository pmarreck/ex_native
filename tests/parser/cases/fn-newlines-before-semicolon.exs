# A `;` after `fn` keeps the newline count, even before an operator that
# continues a line, where a newline alone is dropped.
fn
; .. -> 1
end
fn ;

.. -> 1
end
fn

; // 0 -> 1
end
fn
.. -> 1
end
