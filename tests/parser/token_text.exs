# Writes test vectors of the Erlang term text yecc gives the token pinned
# Elixir's parser stops before, which its "syntax error before: " errors
# carry: io_lib:format("~tp", [Term]) of pinned OTP. It runs only in tests;
# nothing it produces ships.
#
#   elixir token_text.exs OUT NAME=DIR [NAME=DIR ...]
#
# The terms are every token pinned Elixir's tokenizer produces for the .ex
# and .exs files of the corpus directories, whole and, for a token of three
# elements, its value (yecc prints one or the other), and terms at the edges
# of io_lib_pretty's layout: lengths around the 80-column line, nested and
# tagged tuples, improper lists, binaries written as strings or as numbers,
# bitstrings, big integers, floats on both sides of each switch between
# fixed and scientific notation, and atoms that need quotes. OUT holds one record
# per distinct term: a u32 length and the term in Erlang's external format,
# then a u32 length and its text in UTF-8, lengths big-endian. The
# parserTokenText check compares the parser's text with them.

defmodule TokenText do
  def main([out | corpora]) when corpora != [] do
    files =
      for corpus <- corpora,
          [_name, dir] = String.split(corpus, "=", parts: 2),
          path <- Path.wildcard(Path.join(dir, "**/*.{ex,exs}")) |> Enum.sort(),
          do: path

    from_corpus =
      files
      |> Task.async_stream(&tokens/1, ordered: true, timeout: :infinity)
      |> Enum.flat_map(fn {:ok, terms} -> terms end)

    terms = Enum.uniq(from_corpus ++ edges())
    records = Enum.map(terms, &record/1)
    File.write!(out, records)
    IO.puts("#{length(terms)} terms from #{length(files)} files and #{length(edges())} edge cases")
  end

  defp tokens(path) do
    source = path |> File.read!() |> String.to_charlist()

    tokens =
      case :elixir_tokenizer.tokenize(source, 1, 1, []) do
        {:ok, _line, _column, _warnings, tokens, terminators} -> tokens ++ terminators
        {:error, _info, _rest, _warnings, so_far} -> so_far
      end

    Enum.flat_map(tokens, fn
      {_category, _location, value} = token -> [token, value]
      token -> [token]
    end)
  end

  defp edges do
    numbers = for n <- 20..32, do: Enum.to_list(1..n)
    long_binary = :binary.copy(<<1, 2, 255>>, 60)

    numbers ++
      for(n <- 20..32, do: List.to_tuple(Enum.to_list(1..n))) ++
      for(n <- 20..32, do: {:sigil, Enum.to_list(1..n)}) ++
      for(n <- 60..90, do: List.duplicate(?a, n)) ++
      [
        {:a, {:b, {:c, {:d, Enum.to_list(1..40)}}}},
        {:a_very_long_tag_name_that_is_wider_than_four, Enum.to_list(1..40), :x, [1, 2]},
        {{:untagged, 1}, Enum.to_list(1..40)},
        Enum.map(1..20, &{:tuple, &1, [&1]}),
        [1 | 2],
        [:a, :b | :c],
        Enum.to_list(1..30) ++ :tail,
        [Enum.to_list(1..40) | Enum.to_list(41..60)],
        long_binary,
        {:bin, long_binary, :more},
        <<1, 2::3>>,
        <<5::3>>,
        :binary.copy("ascii text ", 10),
        :binary.copy("é", 50),
        <<233, 104>>,
        "д",
        "line\nbreak\ttab",
        <<0, 127>>,
        2 ** 70,
        -(2 ** 70),
        [0x434],
        ~c"a\"b\\c\n\t\e",
        [127],
        [160, 255],
        :end,
        :maybe,
        :else,
        :Foo,
        :"a b",
        :"",
        :ä,
        :д,
        :"a\nb",
        :"it's",
        :"a\\b",
        :"Ä",
        {},
        [],
        <<>>,
        {[], {}, <<>>},
        {:atom, {1, 2, ~c"x"}, :x}
      ] ++ floats()
  end

  # Floats on both sides of each switch between fixed and scientific
  # notation, and near 2^53, where float_to_list/2 has special cases.
  defp floats do
    powers = for e <- -6..22, do: :math.pow(10, e)
    near = for e <- 50..56, d <- [-2, -1, 0, 1, 2], do: :math.pow(2, e) + d
    scaled = for e <- [0, 1, 2], m <- [1.5, 12.34, 123_456_789.0, 1_234_567_890_123.0], do: m * :math.pow(10, e)
    tiny = [5.0e-324, 2.2250738585072014e-308, 1.7976931348623157e308, 0.1, 0.30000000000000004, 1.0e-5]
    Enum.flat_map(powers ++ near ++ scaled ++ tiny, &[&1, -&1]) ++ [0.0, -0.0]
  end

  defp record(term) do
    binary = :erlang.term_to_binary(term, [:deterministic])
    text = :io_lib.format(~c"~tp", [term]) |> IO.chardata_to_string()
    [<<byte_size(binary)::32>>, binary, <<byte_size(text)::32>>, text]
  end
end

TokenText.main(System.argv())
