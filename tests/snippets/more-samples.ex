defmodule Tail do

  import Kernel, except: [match?: 2]

  def match?("", _) do
    false
  end

  def match?(word, word) do
    true
  end

  def match?(<<_::utf8, rest::binary>>, ending) do
    match?(rest, ending)
  end

  def trunc(text, ending) do
    do_trunc("", text, ending)
  end

  defp do_trunc(stuff, text, text) do
    stuff
  end

  defp do_trunc(stuff, "", _) do
    stuff
  end

  defp do_trunc(accum, <<h::utf8, rest::binary>>, ending) do
    do_trunc(<<accum::binary, h::utf8>>, rest, ending)
  end

  def rstrip(text, strip_char \\ " ") do
    String.trim_trailing(text, strip_char)
  end
end


defmodule Halton do
  # Emits a stream of tuples of {numerator, denominator} fractions
  # because I hate floats
  def sequence(b) do
    Stream.resource(
      fn -> {0, 1} end,
      fn {n, d} ->
        {n, d} = compute_next_halton_term(n, d, b)
        {[_fraction = {n, d}], {n, d}}
      end,
      fn x -> x end
    )
  end

  defp compute_next_halton_term(n, d, b) do
    x = d - n
    if x == 1 do
      {1, d * b}
    else
      y = div(d, b)
      y = find_y(y, b, x)
      n = (b + 1) * y - x
      {n, d}
    end
  end

  defp find_y(y, b, x) do
    if x <= y do
      find_y(div(y, b), b, x)
    else
      y
    end
  end
end

defmodule Cookie do
  def run([{"Set-Cookie", _}, {"Set-Cookie", value} | _]), do: value
  def run([{"Set-Cookie", value} | _]), do: value
  def run([_ | rest]), do: run(rest)
  def run([]), do: nil
end

defmodule NativeAdditionalSamples do
  def tails do
    [text, ending, strip] = System.argv()
    IO.puts(Tail.match?(text, ending))
    IO.puts(Tail.trunc(text, ending))
    IO.puts(Tail.rstrip(text, strip))
  end

  def halton do
    [base, count] = System.argv()
    Enum.each(Enum.take(Halton.sequence(String.to_integer(base)), String.to_integer(count)), fn
      {numerator, denominator} -> IO.puts("#{numerator}/#{denominator}")
    end)
  end

  def cookie do
    headers =
      case System.argv() do
        [] -> []
        ["one"] -> [{"Set-Cookie", "first"}]
        ["two"] -> [{"Set-Cookie", "first"}, {"Set-Cookie", "second"}, {"Other", "last"}]
        _ -> [{"Other", "ignored"}, {"Set-Cookie", "later"}]
      end

    IO.puts(Cookie.run(headers) || "none")
  end
end
