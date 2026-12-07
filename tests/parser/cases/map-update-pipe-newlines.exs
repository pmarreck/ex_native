# A map update's `|` records the newlines after it, none when they come
# before `..` (Elixir's tokenizer drops them), and otherwise those before it.
%{x |
.. , .. }
%{x
|
..}
%{x |

a: 1}
%{x
| a: 1}
