%% A grammar compared with yecc beside Elixir's, for what Elixir's grammar
%% leaves unexercised: conflicts resolved by nonassociativity (`a < b < c`
%% has no action), a shift chosen for lack of precedence (the dangling
%% `else`), a precedence given to a nonterminal, empty rules, and actions
%% split over lines.

Nonterminals program statements statement opt_semi expr unary_op_eol args.
Terminals int id '+' '-' '*' '^' '<' '==' 'if' 'then' 'else' '(' ')' ','
  ';' '!' eol.
Rootsymbol program.
Expect 1.

Nonassoc  50 '<' '=='.
Left     100 '+' '-'.
Left     200 '*'.
Nonassoc 250 unary_op_eol.
Right    300 '^'.

program -> statements : '$1'.
statements -> '$empty' : [].
statements -> statement opt_semi statements : ['$1' | '$3'].
opt_semi -> '$empty' : nil.
opt_semi -> ';' : semi.
statement -> 'if' expr 'then' statement : {'if', '$2', '$4'}.
statement -> 'if' expr 'then' statement 'else' statement :
  {'if', '$2', '$4', '$6'}.
statement -> expr : '$1'.
expr -> expr '+' expr : {'+', '$1', '$3'}.
expr -> expr '-' expr : {'-', '$1', '$3'}.
expr -> expr '*' expr : {'*', '$1', '$3'}.
expr -> expr '^' expr : {'^', '$1', '$3'}.
expr -> expr '<' expr : {'<', '$1', '$3'}.
expr -> expr '==' expr : {'==', '$1', '$3'}.
expr -> unary_op_eol expr : {'!', '$2'}.
expr -> id '(' args ')' : {call, '$1', '$3'}.
expr -> int : '$1'.
expr -> id : '$1'.
unary_op_eol -> '!' : '$1'.
unary_op_eol -> '!' eol : '$1'.
args -> '$empty' : [].
args -> expr : ['$1'].
args -> expr ',' args : ['$1' | '$3'].

Erlang code.
