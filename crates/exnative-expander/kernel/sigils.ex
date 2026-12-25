# Sigils. A lowercase sigil reads the escapes of its text, as Elixir's
# documentation lists them, and keeps its interpolations.

# The text with its escapes read: `\xHH` a byte, `\uHHHH` and `\u{H...}`
# a code point in UTF-8, the letters of control characters, and any
# other character as itself. A line continuation and `\x{...}` stop
# until a case compares them.
defp unescape(text), do: unescape(text, <<>>)

defp unescape(<<>>, acc), do: acc
defp unescape(<<?\\, ?\n, _::binary>>, _acc), do: unverified({:sigil, :continuation})
defp unescape(<<?\\, ?x, ?{, _::binary>>, _acc), do: unverified({:sigil, :braced_byte})

defp unescape(<<?\\, ?x, high, low, rest::binary>> = text, acc) do
  case {hex(high), hex(low)} do
    {nil, _} -> unverified({:sigil, :short_byte, text})
    {_, nil} -> unverified({:sigil, :short_byte, text})
    {h, l} -> unescape(rest, <<acc::binary, :erlang.+(:erlang.*(h, 16), l)>>)
  end
end

defp unescape(<<?\\, ?u, ?{, rest::binary>>, acc) do
  {point, rest} = braced_hex(rest, 0, 0)
  unescape(rest, <<acc::binary, point::utf8>>)
end

defp unescape(<<?\\, ?u, a, b, c, d, rest::binary>> = text, acc) do
  case :lists.member(nil, [hex(a), hex(b), hex(c), hex(d)]) do
    true -> unverified({:sigil, :short_unicode, text})
    false -> unescape(rest, <<acc::binary, hex_value([a, b, c, d])::utf8>>)
  end
end

defp unescape(<<?\\, char::utf8, rest::binary>>, acc) do
  unescape(rest, <<acc::binary, escaped(char)::utf8>>)
end

# Consume a whole literal run at once. A long documentation string must
# not take one evaluator call per byte. Consume the first byte even for
# a final backslash, which starts no escape sequence.
defp unescape(<<byte, rest::binary>> = text, acc) do
  case :binary.match(rest, <<?\\>>) do
    :nomatch -> <<acc::binary, text::binary>>
    {size, 1} ->
      <<literal::binary-size(^size), tail::binary>> = rest
      unescape(tail, <<acc::binary, byte, literal::binary>>)
  end
end

# The digits of `\u{...}` up to its brace, one to six of them.
defp braced_hex(<<?}, rest::binary>>, value, count) when :erlang.>(count, 0) do
  {value, rest}
end

defp braced_hex(<<digit, rest::binary>>, value, count) when :erlang.<(count, 6) do
  case hex(digit) do
    nil -> unverified({:sigil, :braced_unicode})
    n -> braced_hex(rest, :erlang.+(:erlang.*(value, 16), n), :erlang.+(count, 1))
  end
end

defp braced_hex(_, _, _), do: unverified({:sigil, :braced_unicode})

defp hex_value(digits), do: :lists.foldl(fn digit, acc -> :erlang.+(:erlang.*(acc, 16), hex(digit)) end, 0, digits)

defp hex(c) when :erlang.>=(c, ?0) and :erlang."=<"(c, ?9), do: :erlang.-(c, ?0)
defp hex(c) when :erlang.>=(c, ?a) and :erlang."=<"(c, ?f), do: :erlang.-(c, 87)
defp hex(c) when :erlang.>=(c, ?A) and :erlang."=<"(c, ?F), do: :erlang.-(c, 55)
defp hex(_), do: nil

# The character an escaped letter stands for.
defp escaped(?0), do: 0
defp escaped(?a), do: 7
defp escaped(?b), do: 8
defp escaped(?d), do: 127
defp escaped(?e), do: 27
defp escaped(?f), do: 12
defp escaped(?n), do: 10
defp escaped(?r), do: 13
defp escaped(?s), do: 32
defp escaped(?t), do: 9
defp escaped(?v), do: 11
defp escaped(char), do: char

# The parts of interpolated text: each literal part read, and each
# interpolation, `expr::binary`, kept.
defp unescape_parts(parts) do
  :lists.map(
    fn
      part when :erlang.is_binary(part) -> unescape(part)
      part -> part
    end,
    parts
  )
end

# The code points of UTF-8 text, which holds no backslash.
defp codepoints(<<>>), do: []
defp codepoints(<<point::utf8, rest::binary>>), do: [point | codepoints(rest)]

# The words of ASCII text, split at its whitespace.
defp words(text), do: words(text, <<>>, [])
defp words(<<>>, <<>>, acc), do: :lists.reverse(acc)
defp words(<<>>, word, acc), do: :lists.reverse([word | acc])

defp words(<<char::utf8, rest::binary>>, word, acc) do
  case {:lists.member(char, [?\s, ?\t, ?\n, ?\r, ?\f, ?\v]), word} do
    {true, <<>>} -> words(rest, <<>>, acc)
    {true, _} -> words(rest, <<>>, [word | acc])
    {false, _} -> words(rest, <<word::binary, word_char(char)::utf8>>, acc)
  end
end

# A character of a word: any but the other characters Unicode counts
# as white space, which no case has compared yet.
defp word_char(char) do
  spaces = [0x85, 0xA0, 0x1680, 0x2028, 0x2029, 0x202F, 0x205F, 0x3000]

  case {:lists.member(char, spaces), :erlang.>=(char, 0x2000), :erlang."=<"(char, 0x200A)} do
    {true, _, _} -> unverified({:sigil, :unicode_space, char})
    {_, true, true} -> unverified({:sigil, :unicode_space, char})
    _ -> char
  end
end

# A word as the modifier asks: a string, an atom or a charlist.
defp word(word, []), do: word
defp word(word, [?s]), do: word
defp word(word, [?a]), do: :erlang.binary_to_atom(word, :utf8)
defp word(word, [?c]), do: codepoints(word)

# `~s(text)`: the text, a string.
defmacro sigil_s({:<<>>, _, [text]}, []) when :erlang.is_binary(text), do: unescape(text)
defmacro sigil_s({:<<>>, meta, parts}, []), do: {:<<>>, meta, unescape_parts(parts)}

# `~c"text"`: the text's code points, a charlist.
defmacro sigil_c({:<<>>, _, [text]}, []) when :erlang.is_binary(text), do: codepoints(unescape(text))

defmacro sigil_c({:<<>>, _, parts}, []) do
  pieces =
    :lists.map(
      fn
        part when :erlang.is_binary(part) -> unescape(part)
        {:"::", _, [expression, {:binary, _, _}]} -> expression
      end,
      parts
    )

  {{:., [], [List, :to_charlist]}, [], [pieces]}
end

# `~w(words)`: the text's words, as strings, atoms or charlists.
defmacro sigil_w({:<<>>, _, [text]}, modifiers) when :erlang.is_binary(text) do
  :lists.map(fn each -> word(each, modifiers) end, words(unescape(text)))
end

# With interpolation the split, and any per-word conversion, must
# happen at runtime. Preserve the location on the input bitstring.
defmacro sigil_w({:<<>>, meta, parts}, modifiers) do
  text = {:<<>>, meta, unescape_parts(parts)}
  words = {{:., [], [String, :split]}, [], [text]}

  case modifiers do
    [] -> words
    [?s] -> words
    [?a] -> convert_words(words, :to_atom)
    [?c] -> convert_words(words, :to_charlist)
  end
end

defp convert_words(words, function) do
  name = {{:., [], [String, function]}, [no_parens: true], []}
  convert = {:&, [], [{:/, [context: Kernel, imports: [{2, Kernel}]], [name, 1]}]}
  {{:., [], [:lists, :map]}, [], [convert, words]}
end

# The uppercase sigils take their text as it is written, escapes and
# all: `~S` a string, `~C` its code points and `~W` its words.
defmacro sigil_S({:<<>>, _, [text]}, []) when :erlang.is_binary(text), do: text
defmacro sigil_C({:<<>>, _, [text]}, []) when :erlang.is_binary(text), do: codepoints(text)

defmacro sigil_W({:<<>>, _, [text]}, modifiers) when :erlang.is_binary(text) do
  :lists.map(fn each -> word(each, modifiers) end, words(text))
end

# ISO date and time sigils build structs with all fields explicit.
defmacro sigil_D({:<<>>, _, [text]}, []), do: calendar_literal(Date, text)
defmacro sigil_T({:<<>>, _, [text]}, []), do: calendar_literal(Time, text)
defmacro sigil_N({:<<>>, _, [text]}, []), do: calendar_literal(NaiveDateTime, text)
defmacro sigil_U({:<<>>, _, [text]}, []), do: calendar_literal(DateTime, text)

defp calendar_literal(module, text) do
  fields = :exnative_calendar.fields(module, text)
  {:%, [], [module, {:%{}, [], fields}]}
end

# The parser already handles delimiters. Only lowercase sigils can
# interpolate, in which case compilation is deferred to runtime.
defmacro sigil_r({:<<>>, _, [text]}, modifiers) when :erlang.is_binary(text) do
  literal_regex(text, modifiers)
end

defmacro sigil_r({:<<>>, meta, parts}, modifiers) do
  {{:., [], [Regex, :compile!]}, [], [{:<<>>, meta, parts}, :erlang.list_to_binary(modifiers)]}
end

defmacro sigil_R({:<<>>, _, [text]}, modifiers), do: literal_regex(text, modifiers)

defp literal_regex(text, modifiers) do
  options = regex_options(modifiers)
  pattern =
    case :exnative_regex.validate(text, options) do
      :ok ->
        # The exchange reads only source and options inside :re.import.
        exported = {:{}, [], [:re_exported_pattern, <<>>, text, [:export | options], <<>>]}
        {{:., [], [:re, :import]}, [], [exported]}

      {version, code} ->
        # With /E the serialized bytes are part of the visible value.
        {:{}, [], [:re_exported_pattern, version, text, options, code]}
    end

  {:%{}, [], [__struct__: Regex, re_pattern: pattern, source: text, opts: options]}
end

# The options of a regular expression's modifiers, each modifier's
# put before the ones of the modifiers it follows.
defp regex_options(modifiers) do
  :lists.foldl(fn modifier, acc -> :lists.append(regex_option(modifier), acc) end, [], modifiers)
end

defp regex_option(?i), do: [:caseless]
defp regex_option(?x), do: [:extended]
defp regex_option(?s), do: [:dotall, {:newline, :anycrlf}]
defp regex_option(?m), do: [:multiline]
defp regex_option(?u), do: [:unicode, :ucp]
defp regex_option(?f), do: [:firstline]
defp regex_option(?U), do: [:ungreedy]
defp regex_option(?r), do: [:ungreedy]
defp regex_option(?E), do: [:export]
defp regex_option(_), do: :erlang.error(Regex.CompileError)
