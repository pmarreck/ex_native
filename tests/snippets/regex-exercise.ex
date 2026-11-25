defmodule RegexEx do

  def match(a,b) when is_binary(a) and is_binary(b) do
    match(a, b, %{stack: [], matches: [], debug: false})
  end

  def match(a,b,:debug) when is_binary(a) and is_binary(b) do
    match(a, b, %{stack: [], matches: [], debug: true})
  end

  def match(pattern, subject, %{stack: [:set_chars_context | stack], matches: matches, debug: debug}) do
    case String.split(pattern, "]", parts: 2) do
      ["", _] -> raise "empty character set"
      [members, rest] ->
        match_set(members, rest, subject, %{stack: stack, matches: matches, debug: debug})
      [_] -> raise "unterminated character set"
    end
  end

  def match("",_b,_state = %{stack: _stack, matches: matches, debug: debug}) do
    if debug do
      IO.puts "No regex context left. Returning matches"
    end
    matches
  end

  def match(<<?/, t::binary>>, b, _state = %{stack: [], matches: [], debug: debug}) do
    if debug do
      IO.puts "Beginning regex context"
    end
    match(t, b, %{stack: [:regex_context], matches: [], debug: debug})
  end

  def match(<<?/>>, b, _state = %{stack: [:regex_context], matches: matches, debug: debug}) do
    if debug do
      IO.puts "Ending regex context"
    end
    match("", b, %{stack: [], matches: matches, debug: debug})
  end

  def match(<<_m::utf8, _s::binary>>, <<_n::utf8, _t::binary>>, _state = %{stack: [], matches: _matches, debug: _debug}) do
    raise "no regex state to match on (missing / at start and/or end)"
  end

  # ? modifier, nonspecial character prior

  def match(<<m::utf8, ??, s::binary>>, <<n::utf8, t::binary>>, state = %{stack: _stack, matches: _matches, debug: _debug}) when m == n do
    match(s, t, state)
  end

  def match(<<m::utf8, ??, s::binary>>, rest = <<n::utf8, _t::binary>>, state = %{stack: _stack, matches: _matches, debug: _debug}) when m != n do
    match(s, rest, state)
  end

  # + modifier, nonspecial character prior
  # Rewrite definition based on * (since /ab+c/ == /abb*c/)

  def match(<<m::utf8, ?+, s::binary>>, rest, state = %{stack: _stack, matches: _matches, debug: _debug}) do
    match(<<m::utf8, m::utf8, ?*, s::binary>>, rest, state)
  end

  # def match(r = <<m::utf8, ?+, _s::binary>>, <<n::utf8, o::utf8, t::binary>>, state = %{stack: _stack, matches: _matches, debug: _debug}) when m == n and m == o do
  #   match(r, <<o::utf8, t::binary>>, state)
  # end

  # def match(<<m::utf8, ?+, s::binary>>, <<n::utf8, t::binary>>, state = %{stack: _stack, matches: _matches, debug: _debug}) when m == n do
  #   match(s, t, state)
  # end

  # * modifier, nonspecial character prior

  def match(r = <<m::utf8, ?*, _s::binary>>, <<n::utf8, o::utf8, t::binary>>, state = %{stack: _stack, matches: _matches, debug: debug}) when m == n and m == o do
    if debug do
      IO.puts "found matching * with >1 match"
      IO.puts "r = #{r}"
      IO.puts "s = #{<<n::utf8, o::utf8, t::binary>>}"
    end
    match(r, <<o::utf8, t::binary>>, state)
  end

  def match(r = <<m::utf8, ?*, _s::binary>>, <<n::utf8, t::binary>>, state = %{stack: _stack, matches: _matches, debug: debug}) when m == n do
    if debug do
      IO.puts "found matching * with 1 match"
      IO.puts "r = #{r}"
      IO.puts "s = #{<<n::utf8, t::binary>>}"
    end
    match(r, t, state)
  end

  def match(<<m::utf8, ?*, s::binary>>, "", state = %{stack: _stack, matches: _matches, debug: debug}) do
    if debug do
      IO.puts "found * with empty string, skipping #{<<m::utf8, ?*>>}"
      IO.puts "r = #{<<m::utf8, ?*, s::binary>>}"
    end
    match(s, "", state)
  end

  def match(<<m::utf8, ?*, s::binary>>, rest = <<n::utf8, _t::binary>>, state = %{stack: _stack, matches: _matches, debug: debug}) when m != n do
    if debug do
      IO.puts "found * with no match, skipping #{<<m::utf8, ?*>>}"
      IO.puts "r = #{<<m::utf8, ?*, s::binary>>}"
      IO.puts "rest = #{rest}"
    end
    match(s, rest, state)
  end

  # . (match any character)

  def match(<<?., s::binary>>, _rest = <<_n::utf8, t::binary>>, state = %{stack: _stack, matches: _matches, debug: _debug}) do
    match(s, t, state)
  end

  # match any of a set of characters- start set context
  def match(<<?[, s::binary>>, rest, %{stack: stack, matches: matches, debug: debug}) do
    match(s, rest, %{stack: [:set_chars_context | stack], matches: matches, debug: debug})
  end

  # default match
  def match(<<m::utf8, s::binary>>, <<n::utf8, t::binary>>, state = %{stack: _stack, matches: _matches, debug: debug}) when m == n do
    if debug do
      IO.puts "Default match on character #{<<m>>} in both regex and string"
    end
    match(s, t, state)
  end

  # no match at current character, consume string
  def match(r = <<m::utf8, _s::binary>>, <<n::utf8, t::binary>>, state = %{stack: _stack, matches: _matches, debug: _debug}) when m != n do
    match(r, t, state)
  end

  def match(_, _, %{stack: _stack, matches: [], debug: debug}) do
    if debug do
      IO.puts "No match"
    end
    false
  end

  defp match_set(members, pattern, <<character::utf8, subject::binary>>, state) do
    if members =~ <<character::utf8>> do
      match(pattern, subject, state)
    else
      match_set(members, pattern, subject, state)
    end
  end

  defp match_set(_, _, _, _), do: false
end

defmodule NativeRegexExercise do
  def main do
    case System.argv() do
      [pattern, text] -> display(RegexEx.match(pattern, text))
      ["debug", pattern, text] -> display(RegexEx.match(pattern, text, :debug))
    end
  end

  defp display([]), do: IO.puts("[]")
  defp display(false), do: IO.puts("false")
end
