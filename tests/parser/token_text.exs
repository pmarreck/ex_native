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
  import Bitwise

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

  # Floats where the shorter notation changes, around 2^53, beyond which
  # float_to_list/2 always writes scientific notation, at the extremes, and
  # 20,000 doubles drawn from a fixed seed over every bit pattern that is
  # not an infinity or NaN, and floats exactly between two candidates of the
  # shortest length, which OTP's two notations round differently.
  defp floats do
    powers = for e <- -6..22, do: :math.pow(10, e)
    near = for e <- 50..56, d <- [-2, -1, 0, 1, 2], do: :math.pow(2, e) + d
    scaled = for e <- [0, 1, 2], m <- [1.5, 12.34, 123_456_789.0, 1_234_567_890_123.0], do: m * :math.pow(10, e)
    tiny = [5.0e-324, 2.2250738585072014e-308, 1.7976931348623157e308, 0.1, 0.30000000000000004, 1.0e-5]
    Enum.flat_map(powers ++ near ++ scaled ++ tiny, &[&1, -&1]) ++ [0.0, -0.0] ++ random_floats() ++ ties() ++ ryu_paths()
  end

  # Powers of two and small multiples, whose decimal expansions end in 5
  # (ties in scientific notation), and large numbers with a binary fraction
  # (ties in decimal notation).
  defp ties do
    scientific = for n <- 1..1074, m <- [1, 3, 5, 7], do: m * :math.pow(2, -n)

    decimal =
      for e <- 40..52, k <- 1..4, f <- [0.5, 0.25, 0.75, 0.125, 0.375, 0.625, 0.875],
          do: :math.pow(2, e) + k * 1_000_003 + f

    Enum.flat_map(scientific ++ decimal, &[&1, -&1])
  end

  # Doubles aimed at the branches of OTP's Ryu: every power of two, the
  # boundary where the interval below is closer (mmShift 0), and its
  # neighbors; every subnormal exponent with few mantissa bits; integers with
  # trailing decimal zeros (vrIsTrailingZeros, vmIsTrailingZeros); integers
  # around 2^53 and beyond, where the small-integer path ends; and doubles
  # with few mantissa bits at every exponent, from a fixed seed.
  defp ryu_paths do
    powers =
      for e <- -1022..1023 do
        <<f::float-64>> = <<0::1, e + 1023::11, 0::52>>
        f
      end

    neighbors =
      for e <- -1022..1023, d <- [-1, 1] do
        base = (e + 1023) <<< 52
        <<f::float-64>> = <<base + d::64>>
        f
      end

    subnormals =
      for shift <- 0..51, m <- [1, 3, 5, 7, 0xF, 0x15] do
        bits = (m <<< shift) &&& 0xFFFFFFFFFFFFF
        <<f::float-64>> = <<0::12, bits::52>>
        f
      end

    zeros = for k <- 0..22, m <- [1, 5, 25, 125, 3, 7, 12_345, 99_999], do: m * :math.pow(10, k) * 1.0

    integers =
      for e <- 50..64, d <- -64..64//7 do
        :math.pow(2, e) + d * 1.0
      end ++ (for n <- 1..40, do: (1 <<< 53) - n * 1.0)

    :rand.seed(:exsss, {2026, 12, 8})

    sparse =
      for _ <- 1..3000 do
        bits = :rand.uniform(1 <<< 10) - 1
        exp = :rand.uniform(2046)
        shift = :rand.uniform(42) - 1
        mantissa = (bits <<< shift) &&& 0xFFFFFFFFFFFFF
        <<f::float-64>> = <<0::1, exp::11, mantissa::52>>
        f
      end

    Enum.flat_map(powers ++ neighbors ++ subnormals ++ zeros ++ integers ++ sparse, &[&1, -&1])
  end

  defp random_floats do
    :rand.seed(:exsss, {2026, 12, 7})

    Stream.repeatedly(fn -> :rand.uniform(1 <<< 64) - 1 end)
    |> Stream.reject(fn bits -> (bits >>> 52 &&& 0x7FF) == 0x7FF end)
    |> Stream.map(fn bits ->
      <<f::float-64>> = <<bits::64>>
      f
    end)
    |> Enum.take(20_000)
  end

  defp record(term) do
    binary = :erlang.term_to_binary(term, [:deterministic])
    text = :io_lib.format(~c"~tp", [term]) |> IO.chardata_to_string()
    [<<byte_size(binary)::32>>, binary, <<byte_size(text)::32>>, text]
  end
end

TokenText.main(System.argv())
