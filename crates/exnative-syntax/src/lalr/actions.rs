// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2021 The Elixir Team
// SPDX-FileCopyrightText: 2012 Plataformatec
//
// Adapted into Rust by ExNative from the Erlang code of Elixir's
// lib/elixir/src/elixir_parser.yrl (decision 0013).

//! The action of every production of Elixir's grammar, adapted to Rust:
//! one arm per group of productions with the same action, matched without
//! a wildcard, so a production without an action does not compile. Each
//! arm does what its Erlang action does (`'$1'` is `a[0]`); the literal
//! encoder is never set, so `handle_literal/2,3` returns the literal. The
//! warnings its actions give are in `warn`.

use super::build::{pair_of, triple, with_from_brackets};
use super::messages;
use super::meta::next_is_eol;
use super::stab::{keyword_follow_up, unwrap_splice, unwrap_when};
use super::strings::number_value;
use super::tables::Production as P;
use super::terms::{append, cons, el, kv, location, nil, node, reverse, third};
use super::{Context, Failure};
use crate::term::Term;

fn take<const N: usize>(a: Vec<Term>) -> [Term; N] {
    a.try_into()
        .unwrap_or_else(|a: Vec<Term>| panic!("{} values for {N}", a.len()))
}

/// `'$1'` of a production with one symbol.
fn one(a: Vec<Term>) -> Term {
    let [only] = take(a);
    only
}

/// `'$2'` of a production with two symbols.
fn second(a: Vec<Term>) -> Term {
    let [_, value] = take(a);
    value
}

fn pair(a: Term, b: Term) -> Term {
    Term::tuple(vec![a, b])
}

fn empty_block(meta: Vec<Term>) -> Term {
    node(Term::atom("__block__"), meta, Term::list(vec![]))
}

fn no_args() -> Term {
    pair(Term::list(vec![]), Term::list(vec![]))
}

impl Context {
    pub(super) fn reduce(&self, production: P, a: Vec<Term>) -> Result<Term, Failure> {
        use P::*;
        Ok(match production {
            Accept
            | Expr1
            | Expr2
            | Expr3
            | MatchedExpr6
            | MatchedExpr7
            | UnmatchedExpr9
            | NoParensExpr6
            | NoParensExpr7
            | SubMatchedExpr1
            | SubMatchedExpr4
            | AccessExpr1
            | AccessExpr2
            | AccessExpr13
            | AccessExpr14
            | AccessExpr22
            | AccessExpr28
            | AccessExpr29
            | Eoe1
            | Eoe2
            | Eoe3
            | FnEoe1
            | DoEoe1
            | DoEoe2
            | BlockEoe1
            | BlockEoe2
            | StabEoe1
            | StabExpr1
            | OpenParen1
            | CloseParen1
            | OpenBracket1
            | CloseBracket1
            | OpenBit1
            | CloseBit1
            | OpenCurly1
            | CloseCurly1
            | UnaryOpEol1
            | UnaryOpEol2
            | UnaryOpEol3
            | UnaryOpEol4
            | UnaryOpEol5
            | UnaryOpEol6
            | CaptureOpEol1
            | CaptureOpEol2
            | AtOpEol1
            | AtOpEol2
            | MatchOpEol1
            | DualOpEol1
            | MultOpEol1
            | PowerOpEol1
            | ConcatOpEol1
            | RangeOpEol1
            | TernaryOpEol1
            | XorOpEol1
            | PipeOpEol1
            | AndOpEol1
            | OrOpEol1
            | InOpEol1
            | InMatchOpEol1
            | TypeOpEol1
            | WhenOpEol1
            | StabOpEol1
            | CompOpEol1
            | RelOpEol1
            | ArrowOpEol1
            | DotOp1
            | DotOp2
            | DotIdentifier1
            | DotOpIdentifier1
            | DotDoIdentifier1
            | DotBracketIdentifier1
            | DotParenIdentifier1
            | DotCallIdentifier1
            | CallArgsNoParensExpr1
            | CallArgsNoParensAll1
            | CallArgsNoParensAll2
            | CallArgsNoParensAll3
            | CallArgsNoParensManyStrict1
            | ContainerExpr1
            | ContainerExpr2
            | CallArgsParensExpr1
            | CallArgsParensExpr2
            | ListArgs1
            | MapBaseExpr1
            | AssocOpEol1
            | AssocOpEol2
            | AssocExpr5
            | MapOp1
            | MapOp2 => a.into_iter().next().unwrap(),
            OpenParen2 | OpenBracket2 | OpenBit2 | OpenCurly2 | FnEoe2 | MatchOpEol2
            | DualOpEol2 | MultOpEol2 | PowerOpEol2 | ConcatOpEol2 | RangeOpEol2
            | TernaryOpEol2 | XorOpEol2 | PipeOpEol2 | AndOpEol2 | OrOpEol2 | InOpEol2
            | InMatchOpEol2 | TypeOpEol2 | WhenOpEol2 | StabOpEol2 | CompOpEol2 | RelOpEol2
            | ArrowOpEol2 => {
                let [token, eol] = take(a);
                next_is_eol(token, &eol)
            }
            CloseParen2 | CloseBracket2 | CloseBit2 | CloseCurly2 | Map1 => second(a),
            Grammar1 | Grammar6 => {
                let start = Term::tuple(vec![Term::int(1), Term::int(1), nil()]);
                empty_block(self.meta_from_location(&start))
            }
            Grammar2 => self.build_block(reverse(one(a)), vec![]),
            Grammar3 => self.build_block(reverse(second(a)), vec![]),
            Grammar4 => {
                let [list, eoe] = take(a);
                self.build_block(reverse(self.annotate_eoe(&eoe, list)), vec![])
            }
            Grammar5 => {
                let [_, list, eoe] = take(a);
                self.build_block(reverse(self.annotate_eoe(&eoe, list)), vec![])
            }
            ExprList1
            | Stab1
            | CallArgsNoParensOne1
            | CallArgsNoParensOne2
            | CallArgsNoParensAmbig1
            | ContainerArgsBase1
            | CallArgsParensBase1
            | BlockList1
            | AssocBase1 => Term::list(vec![one(a)]),
            ExprList2 | Stab2 => {
                let [list, eoe, expr] = take(a);
                cons(expr, self.annotate_eoe(&eoe, list))
            }
            StabEoe2 => {
                let [list, eoe] = take(a);
                self.annotate_eoe(&eoe, list)
            }
            MatchedExpr1 | UnmatchedExpr1 | UnmatchedExpr2 | UnmatchedExpr3 | NoParensExpr1 => {
                let [left, op] = take(a);
                self.build_op_pair(left, op)?
            }
            UnmatchedExpr4 => {
                let [left, op] = take(a);
                self.warn_no_parens_after_do_op(&op);
                self.build_op_pair(left, op)?
            }
            MatchedExpr2 | MatchedExpr3 | MatchedExpr4 | MatchedExpr5 | UnmatchedExpr5
            | UnmatchedExpr6 | UnmatchedExpr7 | UnmatchedExpr8 | NoParensExpr2 | NoParensExpr3
            | NoParensExpr4 | NoParensExpr5 | MapBaseExpr2 | MapBaseExpr3 | MapBaseExpr4 => {
                let [op, expr] = take(a);
                self.build_unary_op(&op, expr)
            }
            BlockExpr1 => {
                let [call, args, block] = take(a);
                self.build_parens(call, args, block)
            }
            BlockExpr2 => {
                let [call, args1, args2, block] = take(a);
                self.build_nested_parens(call, args1, args2, block)
            }
            BlockExpr3 => {
                let [call, block] = take(a);
                self.build_no_parens_do_block(call, Term::list(vec![]), block)
            }
            BlockExpr4 | BlockExpr5 => {
                let [call, args, block] = take(a);
                self.build_no_parens_do_block(call, args, block)
            }
            MatchedOpExpr1
            | MatchedOpExpr2
            | MatchedOpExpr3
            | MatchedOpExpr4
            | MatchedOpExpr5
            | MatchedOpExpr6
            | MatchedOpExpr7
            | MatchedOpExpr8
            | MatchedOpExpr9
            | MatchedOpExpr10
            | MatchedOpExpr11
            | MatchedOpExpr12
            | MatchedOpExpr13
            | MatchedOpExpr14
            | MatchedOpExpr15
            | MatchedOpExpr16
            | MatchedOpExpr17
            | MatchedOpExpr18
            | UnmatchedOpExpr1
            | UnmatchedOpExpr2
            | UnmatchedOpExpr3
            | UnmatchedOpExpr4
            | UnmatchedOpExpr5
            | UnmatchedOpExpr6
            | UnmatchedOpExpr7
            | UnmatchedOpExpr8
            | UnmatchedOpExpr9
            | UnmatchedOpExpr10
            | UnmatchedOpExpr11
            | UnmatchedOpExpr12
            | UnmatchedOpExpr13
            | UnmatchedOpExpr14
            | UnmatchedOpExpr15
            | UnmatchedOpExpr16
            | UnmatchedOpExpr17
            | UnmatchedOpExpr18
            | NoParensOpExpr1
            | NoParensOpExpr2
            | NoParensOpExpr3
            | NoParensOpExpr4
            | NoParensOpExpr5
            | NoParensOpExpr6
            | NoParensOpExpr7
            | NoParensOpExpr8
            | NoParensOpExpr9
            | NoParensOpExpr10
            | NoParensOpExpr11
            | NoParensOpExpr12
            | NoParensOpExpr13
            | NoParensOpExpr14
            | NoParensOpExpr15
            | NoParensOpExpr16
            | NoParensOpExpr17
            | NoParensOpExpr19
            | StabOpEolAndExpr1
            | EmptyParen1
            | CallArgsNoParensKwExpr1
            | MapClose1
            | MapClose2 => {
                let [first, second] = take(a);
                pair(first, second)
            }
            MatchedOpExpr19 | NoParensOpExpr18 => {
                let [op, expr] = take(a);
                self.warn_pipe(&op, &expr);
                pair(op, expr)
            }
            CallArgsNoParensKwExpr2 => {
                let [key, value] = take(a);
                self.warn_nested_no_parens_keyword(&key, &value);
                pair(key, value)
            }
            NoParensOneAmbigExpr1
            | NoParensOneAmbigExpr2
            | NoParensManyExpr1
            | NoParensManyExpr2
            | NoParensOneExpr1
            | NoParensOneExpr2 => {
                let [call, args] = take(a);
                self.build_call(call, args)
            }
            NoParensZeroExpr1 | NoParensZeroExpr2 => self.build_identifier(one(a)),
            SubMatchedExpr2 | SubMatchedExpr3 => self.build_nullary_op(&take::<1>(a)[0]),
            SubMatchedExpr5 => {
                let [_, kw] = take(a);
                let keyword = match el(&kw, 2) {
                    Term::Atom(name) => name.clone(),
                    _ => String::new(),
                };
                return Err(messages::invalid_kw_identifier(location(&kw), &keyword));
            }
            AccessExpr3 => {
                let [capture, int] = take(a);
                self.build_unary_op(&capture, number_value(&int))
            }
            AccessExpr4 => {
                let [fn_token, stab, end] = take(a);
                self.build_fn(&fn_token, stab, &end)?
            }
            AccessExpr5 => {
                let [open, stab, close] = take(a);
                self.build_paren_stab(&open, stab, &close)?
            }
            AccessExpr6 => {
                let [open, _, stab, close] = take(a);
                self.build_paren_stab(&open, stab, &close)?
            }
            AccessExpr7 => {
                let [open, _, close] = take(a);
                self.build_paren_stab(&open, Term::list(vec![]), &close)?
            }
            KwCall2 => {
                let [base, comma] = take(a);
                self.warn_trailing_comma(&comma);
                reverse(base)
            }
            AccessExpr8 => {
                let [empty] = take(a);
                self.warn_empty_paren(&empty);
                empty_block(self.parens_meta(&empty))
            }
            AccessExpr9 | AccessExpr10 => number_value(&take::<1>(a)[0]),
            AccessExpr11 | AccessExpr24 | AccessExpr25 | KwEol1 | KwEol2 | BlockItem2 => {
                let token = a.into_iter().next().unwrap();
                match production {
                    BlockItem2 => pair(third(&token).clone(), empty_block(vec![])),
                    _ => third(&token).clone(),
                }
            }
            AccessExpr12 => {
                let [args, _] = pair_of(one(a));
                args
            }
            AccessExpr15 => Term::atom("true"),
            AccessExpr16 => Term::atom("false"),
            AccessExpr17 => nil(),
            AccessExpr18 => self.build_bin_string(&take::<1>(a)[0], self.delimiter("\""))?,
            AccessExpr19 => self.build_list_string(&take::<1>(a)[0], self.delimiter("'"))?,
            AccessExpr20 => self.build_heredoc(&take::<1>(a)[0], false)?,
            AccessExpr21 => self.build_heredoc(&take::<1>(a)[0], true)?,
            AccessExpr23 => self.build_sigil(&take::<1>(a)[0])?,
            AccessExpr26 | AccessExpr27 => {
                let token = one(a);
                let extra = self.atom_delimiter_meta(&token);
                self.build_quoted_atom(&token, production == AccessExpr26, extra)?
            }
            KwEol3 | KwEol4 | KwEol5 | KwEol6 => {
                let token = a.into_iter().next().unwrap();
                let extra = self.kw_identifier_meta(&token);
                self.build_quoted_atom(&token, matches!(production, KwEol3 | KwEol4), extra)?
            }
            ParensCall1 => {
                let [call, args] = take(a);
                self.build_parens(call, args, no_args())
            }
            ParensCall2 => {
                let [call, args1, args2] = take(a);
                self.build_nested_parens(call, args1, args2, no_args())
            }
            BracketArg1 | BracketArg2 => {
                let [open, args, close] = take(a);
                self.build_access_arg(&open, args, &close)
            }
            BracketArg3 => {
                let [open, args, _, close] = take(a);
                self.build_access_arg(&open, args, &close)
            }
            BracketArg4 => {
                let [_, _, comma, _, _] = take(a);
                return Err(messages::at(
                    location(&comma),
                    messages::text(messages::TOO_MANY_ACCESS),
                    "','",
                ));
            }
            BracketExpr1 => {
                let [call, arg] = take(a);
                self.build_access(self.build_identifier(call), with_from_brackets(arg))
            }
            BracketExpr2 => {
                let [expr, arg] = take(a);
                self.build_access(expr, with_from_brackets(arg))
            }
            BracketAtExpr1 => {
                let [op, call, arg] = take(a);
                let target = self.build_unary_op(&op, self.build_identifier(call));
                self.build_access(target, with_from_brackets(arg))
            }
            BracketAtExpr2 => {
                let [op, expr, arg] = take(a);
                self.build_access(self.build_unary_op(&op, expr), with_from_brackets(arg))
            }
            DoBlock1 | DoBlock2 | DoBlock3 | DoBlock4 => self.do_block(production, a)?,
            StabExpr2 => self.build_op_pair(Term::list(vec![]), one(a))?,
            StabExpr3 => {
                let [parens, op] = take(a);
                self.build_op_with_meta(Term::list(vec![]), op, self.parens_meta(&parens))?
            }
            StabExpr4 => {
                let [parens, when, expr, op] = take(a);
                let guard = node(
                    Term::atom("when"),
                    self.meta_from_token(&when),
                    Term::list(vec![expr]),
                );
                self.build_op_with_meta(Term::list(vec![guard]), op, self.parens_meta(&parens))?
            }
            StabExpr5 => {
                let [args, op] = take(a);
                self.build_op_pair(unwrap_when(unwrap_splice(args)), op)?
            }
            StabExpr6 => {
                let [parens, op] = take(a);
                let meta = self.parens_meta(&parens);
                let [_, args, _] = triple(parens);
                self.build_op_with_meta(unwrap_splice(args), op, meta)?
            }
            StabExpr7 => {
                let [parens, when, expr, op] = take(a);
                let meta = self.parens_meta(&parens);
                let [_, args, _] = triple(parens);
                let args = append(unwrap_splice(args), Term::list(vec![expr]));
                let guard = node(Term::atom("when"), self.meta_from_token(&when), args);
                self.build_op_with_meta(Term::list(vec![guard]), op, meta)?
            }
            StabOpEolAndExpr2 => {
                let stab = one(a);
                self.warn_empty_stab_clause(&stab);
                pair(stab, nil())
            }
            BlockItem1 => {
                let [token, stab] = take(a);
                pair(third(&token).clone(), self.build_stab(stab, vec![])?)
            }
            BlockList2 => {
                let [item, list] = take(a);
                cons(item, list)
            }
            DotIdentifier2
            | DotOpIdentifier2
            | DotDoIdentifier2
            | DotBracketIdentifier2
            | DotParenIdentifier2 => {
                let [left, dot, right] = take(a);
                self.build_dot(&dot, left, &right)
            }
            DotAlias1 => self.build_alias(&take::<1>(a)[0]),
            DotAlias2 => {
                let [left, dot, alias] = take(a);
                self.build_dot_alias(&dot, left, &alias)?
            }
            DotAlias3 => {
                let [left, dot, open, close] = take(a);
                let extra = self.newlines_pair(&open, &close);
                self.build_dot_container(&dot, left, Term::list(vec![]), extra)
            }
            DotAlias4 => {
                let [left, dot, open, args, close] = take(a);
                let extra = self.newlines_pair(&open, &close);
                self.build_dot_container(&dot, left, args, extra)
            }
            DotCallIdentifier2 => {
                let [left, dot] = take(a);
                node(
                    Term::atom("."),
                    self.meta_from_token(&dot),
                    Term::list(vec![left]),
                )
            }
            CallArgsNoParensExpr2 | CallArgsParensExpr3 | ContainerExpr3 => {
                let expr = one(a);
                let what = match production {
                    ContainerExpr3 => messages::NO_PARENS_CONTAINER,
                    _ => messages::NO_PARENS_MANY,
                };
                return Err(messages::with_meta(
                    el(&expr, 1),
                    messages::text(what),
                    "','",
                ));
            }
            CallArgsNoParensCommaExpr1 | CallArgsNoParensMany1 => {
                let [first, _, second] = take(a);
                match production {
                    CallArgsNoParensMany1 => Term::list(vec![first, second]),
                    _ => Term::list(vec![second, first]),
                }
            }
            CallArgsNoParensCommaExpr2 | ContainerArgsBase2 | CallArgsParensBase2 | AssocBase2 => {
                let [list, _, expr] = take(a);
                cons(expr, list)
            }
            CallArgsNoParensMany2
            | ContainerArgs1
            | ContainerArgs2
            | KwCall1
            | KwData1
            | KwData2
            | ListArgs2
            | ListArgs3
            | Assoc1
            | Assoc2 => reverse(a.into_iter().next().unwrap()),
            CallArgsNoParensMany3 | ContainerArgs3 => {
                let [list, _, last] = take(a);
                reverse(cons(last, list))
            }
            CallArgsNoParensManyStrict2 | CallArgsNoParensManyStrict3 => {
                let [open, _, _] = take(a);
                return Err(messages::at(
                    location(&open),
                    messages::text(messages::NO_PARENS_STRICT),
                    "'('",
                ));
            }
            StabParensMany1 => {
                let [open, kw, close] = take(a);
                Term::tuple(vec![open, Term::list(vec![kw]), close])
            }
            StabParensMany2 => Term::tuple(Vec::from(take::<3>(a))),
            CallArgsParens1 => {
                let [open, close] = take(a);
                pair(
                    Term::list(self.newlines_pair(&open, &close)),
                    Term::list(vec![]),
                )
            }
            CallArgsParens2 | CallArgsParens3 => {
                let [open, arg, close] = take(a);
                pair(
                    Term::list(self.newlines_pair(&open, &close)),
                    Term::list(vec![arg]),
                )
            }
            CallArgsParens4 => {
                let [open, args, close] = take(a);
                pair(Term::list(self.newlines_pair(&open, &close)), reverse(args))
            }
            CallArgsParens5 => {
                let [open, args, _, kw, close] = take(a);
                pair(
                    Term::list(self.newlines_pair(&open, &close)),
                    reverse(cons(kw, args)),
                )
            }
            KwBase1 => {
                let [key, value] = take(a);
                Term::list(vec![pair(key, value)])
            }
            KwBase2 => {
                let [list, _, key, value] = take(a);
                cons(pair(key, value), list)
            }
            KwCall3 | KwData3 => {
                let [list, comma, expr] = take(a);
                let follow_up = match production {
                    KwCall3 => messages::CALL_FOLLOW_UP,
                    _ => messages::DATA_FOLLOW_UP,
                };
                keyword_follow_up(&comma, list, expr, follow_up)?
            }
            CallArgsNoParensKw1 => Term::list(vec![one(a)]),
            CallArgsNoParensKw2 => {
                let [kw, _, rest] = take(a);
                cons(kw, rest)
            }
            CallArgsNoParensKw3 => {
                let [kw, comma, expr] = take(a);
                keyword_follow_up(&comma, Term::list(vec![kw]), expr, messages::CALL_FOLLOW_UP)?
            }
            ListArgs4 => {
                let [list, _, kw] = take(a);
                append(reverse(list), kw)
            }
            MapClose3 => {
                let [list, _, kw, close] = take(a);
                pair(append(reverse(list), kw), close)
            }
            List1 => {
                let [open, _] = take(a);
                pair(Term::list(vec![]), location(&open).clone())
            }
            List2 => {
                let [open, args, _] = take(a);
                pair(args, location(&open).clone())
            }
            Tuple1 => {
                let [open, close] = take(a);
                self.build_tuple(&open, Term::list(vec![]), &close)
            }
            Tuple3 => {
                let [open, args, close] = take(a);
                self.build_tuple(&open, args, &close)
            }
            Tuple2 | Bitstring2 => {
                let open = a.into_iter().next().unwrap();
                let (context, token) = match production {
                    Tuple2 => ("tuple", "'{'"),
                    _ => ("bitstring", "'<<'"),
                };
                return Err(messages::at(
                    location(&open),
                    messages::bad_keyword(context),
                    token,
                ));
            }
            Bitstring1 => {
                let [open, close] = take(a);
                self.build_container("<<>>", &open, Term::list(vec![]), &close)
            }
            Bitstring3 => {
                let [open, args, close] = take(a);
                self.build_container("<<>>", &open, args, &close)
            }
            AssocExpr1 | AssocExpr2 | AssocExpr3 | AssocExpr4 => {
                let [left, assoc, right] = take(a);
                pair(self.with_assoc_meta(left, &assoc), right)
            }
            AssocUpdate1 | AssocUpdate2 => {
                let [base, pipe, assoc] = take(a);
                Term::tuple(vec![pipe, base, Term::list(vec![assoc])])
            }
            AssocUpdateKw1 | AssocUpdateKw2 => {
                let [base, pipe, kw] = take(a);
                Term::tuple(vec![pipe, base, kw])
            }
            MapArgs1 => {
                let [open, close] = take(a);
                self.build_container("%{}", &open, Term::list(vec![]), &close)
            }
            MapArgs2 => {
                let [open, close] = take(a);
                let [args, close] = pair_of(close);
                self.build_container("%{}", &open, args, &close)
            }
            MapArgs3 | MapArgs6 => {
                let [open, update, close] = take(a);
                self.build_map_update(&open, update, &close, Term::list(vec![]))?
            }
            MapArgs4 => {
                let [open, update, _, close] = take(a);
                self.build_map_update(&open, update, &close, Term::list(vec![]))?
            }
            MapArgs5 => {
                let [open, update, _, close] = take(a);
                let [extra, close] = pair_of(close);
                self.build_map_update(&open, update, &close, extra)?
            }
            Map2 => {
                let [percent, base, args] = take(a);
                node(
                    Term::atom("%"),
                    self.meta_from_token(&percent),
                    Term::list(vec![base, args]),
                )
            }
            Map3 => {
                let [percent, base, _, args] = take(a);
                node(
                    Term::atom("%"),
                    self.meta_from_token(&percent),
                    Term::list(vec![base, args]),
                )
            }
        })
    }

    /// `do_block -> do_eoe [stab_eoe] [block_list] 'end'`:
    /// `{DoEndMeta, [[{do, Body} | Blocks]]}`.
    fn do_block(&self, production: P, a: Vec<Term>) -> Result<Term, Failure> {
        let mut a = a.into_iter();
        let do_token = a.next().unwrap();
        let mut rest: Vec<Term> = a.collect();
        let end = rest.pop().unwrap();
        let meta = self.do_end_meta(&do_token, &end);
        let do_meta = self.meta_from_token(&do_token);
        let mut rest = rest.into_iter();
        let (body, blocks) = match production {
            P::DoBlock1 => (empty_block(do_meta), Term::list(vec![])),
            P::DoBlock2 => (
                self.build_stab(rest.next().unwrap(), do_meta)?,
                Term::list(vec![]),
            ),
            P::DoBlock3 => (empty_block(do_meta), rest.next().unwrap()),
            _ => {
                let body = self.build_stab(rest.next().unwrap(), do_meta)?;
                (body, rest.next().unwrap())
            }
        };
        let keywords = cons(kv("do", body), blocks);
        Ok(pair(Term::list(meta), Term::list(vec![keywords])))
    }
}
