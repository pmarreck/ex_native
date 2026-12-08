// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: Copyright Ericsson AB 1996-2025. All Rights Reserved.
//
// Adapted into Rust by ExNative from pinned Erlang/OTP's
// lib/stdlib/src/io_lib_pretty.erl (the layout of `~tp`).

//! The layout `io_lib_pretty:print/2` gives a term too long for its line:
//! `pp/8` writes it across lines, after `cind/7` has chosen the indentation
//! of tagged tuples. The intermediate form comes from `print_length/7`, in
//! the parent module.

use super::{Node, Shape, atomic, write};

/// `last_depth/2`: 0 while elements follow, one more at the end.
fn last_depth(rest: &[Node], ld: i64) -> i64 {
    if rest.is_empty() { ld + 1 } else { 0 }
}

/// Whether `e`, after a comma, fits on the line (`pp_tail/10`'s and
/// `cind_tail/8`'s test), its arithmetic as OTP writes it.
#[allow(clippy::int_plus_one)]
fn fits_after_comma(e: &Node, col: i64, ll: i64, m: i64, ld1: i64, w: i64) -> bool {
    let elen = 1 + e.len;
    atomic(e)
        && if ld1 == 0 {
            elen + 1 < ll - col && w + elen + 1 <= m
        } else {
            elen < ll - col - ld1 && w + elen + ld1 <= m
        }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn pp(
    node: &Node,
    col: i64,
    ll: i64,
    m: i64,
    tind: i64,
    ind: &str,
    ld: i64,
    w: i64,
) -> String {
    if node.len < ll - col - ld && node.len + w + ld <= m {
        return write(node);
    }
    match &node.shape {
        Shape::List { items, tail } => {
            let inner = pp_list(
                items,
                tail.as_deref(),
                col + 1,
                ll,
                m,
                tind,
                &format!(" {ind}"),
                ld,
                '|',
                w + 1,
            );
            format!("[{inner}]")
        }
        Shape::Tuple {
            tagged: true,
            items,
        } => {
            format!(
                "{{{}}}",
                pp_tag_tuple(items, col, ll, m, tind, ind, ld, w + 1)
            )
        }
        Shape::Tuple {
            tagged: false,
            items,
        } => {
            let inner = pp_list(
                items,
                None,
                col + 1,
                ll,
                m,
                tind,
                &format!(" {ind}"),
                ld,
                ',',
                w + 1,
            );
            format!("{{{inner}}}")
        }
        Shape::Bin { bytes, bits } => {
            pp_binary(bytes, bits, col + 2, ll, m, &format!("  {ind}"), ld, w)
        }
        Shape::Flat(text) => text.clone(),
    }
}

#[allow(clippy::too_many_arguments)]
fn pp_tag_tuple(
    items: &[Node],
    col: i64,
    ll: i64,
    m: i64,
    tind: i64,
    ind: &str,
    ld: i64,
    w: i64,
) -> String {
    let (tag, rest) = (&items[0], &items[1..]);
    let tag_ind = tag.len + 2;
    let tcol = col + tag_ind;
    if tind > 0 && tag_ind > tind {
        let indent = format!("{}{ind}", " ".repeat(tind as usize));
        write(tag)
            + &pp_tail(
                rest,
                None,
                col + tind,
                tcol,
                ll,
                m,
                tind,
                &indent,
                ld,
                ',',
                w + tag.len,
            )
    } else {
        let indent = format!("{}{ind}", " ".repeat(tag_ind as usize));
        write(tag)
            + ","
            + &pp_list(
                rest,
                None,
                tcol,
                ll,
                m,
                tind,
                &indent,
                ld,
                ',',
                w + tag.len + 1,
            )
    }
}

#[allow(clippy::too_many_arguments)]
fn pp_list(
    items: &[Node],
    tail: Option<&Node>,
    col0: i64,
    ll: i64,
    m: i64,
    tind: i64,
    ind: &str,
    ld: i64,
    s: char,
    w: i64,
) -> String {
    let (first, rest) = (&items[0], &items[1..]);
    let (es, we) = pp_element(
        first,
        col0,
        ll,
        m,
        tind,
        ind,
        last_depth_with(rest, tail, ld),
        w,
    );
    es + &pp_tail(rest, tail, col0, col0 + we, ll, m, tind, ind, ld, s, w + we)
}

/// `last_depth/2` where the rest may end in an improper tail.
fn last_depth_with(rest: &[Node], _tail: Option<&Node>, ld: i64) -> i64 {
    last_depth(rest, ld)
}

#[allow(clippy::too_many_arguments)]
fn pp_tail(
    items: &[Node],
    tail: Option<&Node>,
    col0: i64,
    col: i64,
    ll: i64,
    m: i64,
    tind: i64,
    ind: &str,
    ld: i64,
    s: char,
    w: i64,
) -> String {
    if let Some((e, rest)) = items.split_first() {
        let ld1 = last_depth_with(rest, tail, ld);
        if fits_after_comma(e, col, ll, m, ld1, w) {
            let elen = 1 + e.len;
            return format!(",{}", write(e))
                + &pp_tail(
                    rest,
                    tail,
                    col0,
                    col + elen,
                    ll,
                    m,
                    tind,
                    ind,
                    ld,
                    s,
                    w + elen,
                );
        }
        let (es, we) = pp_element(e, col0, ll, m, tind, ind, ld1, 0);
        return format!(",\n{ind}{es}")
            + &pp_tail(rest, tail, col0, col0 + we, ll, m, tind, ind, ld, s, we);
    }
    match tail {
        Some(e)
            if e.len + 1 < ll - col - (ld + 1) && e.len + 1 + w + (ld + 1) <= m && atomic(e) =>
        {
            format!("{s}{}", write(e))
        }
        Some(e) => format!("{s}\n{ind}{}", pp(e, col0, ll, m, tind, ind, ld + 1, 0)),
        None => String::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn pp_element(
    e: &Node,
    col: i64,
    ll: i64,
    m: i64,
    tind: i64,
    ind: &str,
    ld: i64,
    w: i64,
) -> (String, i64) {
    if e.len < ll - col - ld && e.len + w + ld <= m && atomic(e) {
        (write(e), e.len)
    } else {
        // A line break is forced after it.
        (pp(e, col, ll, m, tind, ind, ld, w), ll)
    }
}

/// `pp_binary/7`: the numbers of a binary, broken across lines at commas
/// to fit.
#[allow(clippy::too_many_arguments)]
fn pp_binary(
    bytes: &[String],
    bits: &Option<(String, String)>,
    col: i64,
    ll: i64,
    m: i64,
    ind: &str,
    ld: i64,
    w: i64,
) -> String {
    let n0 = 8.max((ll - col).min(m - 4 - w) - ld);
    let mut n = n0;
    let mut out = String::from("<<");
    // Each piece followed by a comma, then the last piece.
    let mut pieces: Vec<String> = bytes.to_vec();
    if let Some((value, size)) = bits {
        pieces.push(format!("{value}:{size}"));
    }
    let last = pieces.pop().unwrap_or_default();
    for piece in &pieces {
        let len = piece.len() as i64 + 1;
        if n - len < 0 {
            out.push_str(&format!("\n{ind}{piece},"));
            n = n0 - len;
        } else {
            out.push_str(&format!("{piece},"));
            n -= len;
        }
    }
    if last.len() as i64 > n {
        out.push_str(&format!("\n{ind}{last}"));
    } else {
        out.push_str(&last);
    }
    out + ">>"
}

/// `cind/7`'s failure: the indentation would exceed half the line.
pub(super) struct NoGood;

#[allow(clippy::too_many_arguments)]
pub(super) fn cind(
    node: &Node,
    col: i64,
    ll: i64,
    m: i64,
    ind: i64,
    ld: i64,
    w: i64,
) -> Result<i64, NoGood> {
    if node.len < ll - col - ld && node.len + w + ld <= m {
        return Ok(ind);
    }
    match &node.shape {
        Shape::List { items, tail } => {
            cind_list(items, tail.as_deref(), col + 1, ll, m, ind, ld, w + 1)
        }
        Shape::Tuple {
            tagged: true,
            items,
        } => cind_tag_tuple(items, col, ll, m, ind, ld, w + 1),
        Shape::Tuple {
            tagged: false,
            items,
        } => cind_list(items, None, col + 1, ll, m, ind, ld, w + 1),
        Shape::Bin { .. } | Shape::Flat(_) => Ok(ind),
    }
}

#[allow(clippy::too_many_arguments)]
fn cind_tag_tuple(
    items: &[Node],
    col: i64,
    ll: i64,
    m: i64,
    ind: i64,
    ld: i64,
    w: i64,
) -> Result<i64, NoGood> {
    let (tag, rest) = (&items[0], &items[1..]);
    let tag_ind = tag.len + 2;
    let tcol = col + tag_ind;
    if ind > 0 && tag_ind > ind {
        let col1 = col + ind;
        if m + col1 <= ll || col1 <= ll / 2 {
            cind_tail(rest, None, col1, tcol, ll, m, ind, ld, w + tag.len)
        } else {
            Err(NoGood)
        }
    } else if m + tcol < ll || tcol < ll / 2 {
        cind_list(rest, None, tcol, ll, m, ind, ld, w + tag.len + 1)
    } else {
        Err(NoGood)
    }
}

#[allow(clippy::too_many_arguments)]
fn cind_list(
    items: &[Node],
    tail: Option<&Node>,
    col0: i64,
    ll: i64,
    m: i64,
    ind: i64,
    ld: i64,
    w: i64,
) -> Result<i64, NoGood> {
    let (first, rest) = (&items[0], &items[1..]);
    let we = cind_element(first, col0, ll, m, ind, last_depth_with(rest, tail, ld), w)?;
    cind_tail(rest, tail, col0, col0 + we, ll, m, ind, ld, w + we)
}

#[allow(clippy::too_many_arguments)]
fn cind_tail(
    items: &[Node],
    tail: Option<&Node>,
    col0: i64,
    col: i64,
    ll: i64,
    m: i64,
    ind: i64,
    ld: i64,
    w: i64,
) -> Result<i64, NoGood> {
    if let Some((e, rest)) = items.split_first() {
        let ld1 = last_depth_with(rest, tail, ld);
        if fits_after_comma(e, col, ll, m, ld1, w) {
            let elen = 1 + e.len;
            return cind_tail(rest, tail, col0, col + elen, ll, m, ind, ld, w + elen);
        }
        let we = cind_element(e, col0, ll, m, ind, ld1, 0)?;
        return cind_tail(rest, tail, col0, col0 + we, ll, m, ind, ld, we);
    }
    match tail {
        Some(e)
            if e.len + 1 < ll - col - (ld + 1) && e.len + 1 + w + (ld + 1) <= m && atomic(e) =>
        {
            Ok(ind)
        }
        Some(e) => cind(e, col, ll, m, ind, ld + 1, 0),
        None => Ok(ind),
    }
}

#[allow(clippy::too_many_arguments)]
fn cind_element(
    e: &Node,
    col: i64,
    ll: i64,
    m: i64,
    ind: i64,
    ld: i64,
    w: i64,
) -> Result<i64, NoGood> {
    if e.len < ll - col - ld && e.len + w + ld <= m && atomic(e) {
        Ok(e.len)
    } else {
        cind(e, col, ll, m, ind, ld, w)?;
        Ok(ll)
    }
}
