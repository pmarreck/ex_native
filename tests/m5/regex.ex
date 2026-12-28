defmodule NativeInterpolationLabel do
  defstruct [:text]
end

defimpl String.Chars, for: NativeInterpolationLabel do
  def to_string(%NativeInterpolationLabel{text: text}) do
    IO.puts("converting label")
    ["label_", text] |> List.to_string()
  end
end

defmodule NativeInterpolationMissing do
  defstruct [:text]
end

defmodule NativeRegexFixture do
  @compile {:no_warn_undefined, ExNative.Regex}

  def main do
    input = List.first(System.argv(), "É-É")
    pattern = ~r/^(\p{L}+)-\1$/iu
    IO.puts(Regex.match?(pattern, input))
    IO.puts("foobar" =~ ~r/foo(?=bar)/)
    IO.puts(String.match?("FOO", ~r/^foo$/i))
    IO.puts(Regex.match?(~R/^(foo)\1$/, "foofoo"))
    IO.puts(Regex.match?(~r/^x$/ms, "y\r\nx\r\nz"))
    IO.puts(Regex.match?(~r/^\x{00}x$/, <<0, ?x>>))
    %Regex{source: source} = pattern
    IO.puts(source === ~S/^(\p{L}+)-\1$/)
    IO.puts(~r/ex/E === ~r/ex/E)
    IO.puts(~r/ex/ === ~r/ex/)
    IO.puts(<<0, ?x>> =~ <<0>>)
  end

  def invalid do
    Regex.match?(~r/é/u, <<255>>)
  end

  def captures do
    input = List.first(System.argv(), "xb!")

    result =
      case Regex.run(~r/(a)?(b)(c)?/, input) do
        ["b", "", "b"] -> :missing_optional
        ["abc", "a", "b", "c"] -> :all_captured
        nil -> :no_match
      end

    IO.puts(result)
    IO.puts(Regex.run(~r/(a)?/, "x") === [""])
    IO.puts(Regex.run(~r/(a)\x00(b)/, <<?x, ?a, 0, ?b>>) === [<<?a, 0, ?b>>, "a", "b"])
    <<_::3, unaligned::binary-size(5), _::1>> = <<5::3, "xxéZ", 0::1>>
    IO.puts(Regex.run(~r/(é)(Z)/u, unaligned) === ["éZ", "é", "Z"])
  end

  def invalid_capture do
    Regex.run(~r/é/u, <<255>>)
  end

  def capture_options do
    regex = ~r/(a)?(b)(c)?/
    IO.puts(Regex.run(regex, "xb!", return: :index) === [{1, 1}, {-1, 0}, {1, 1}])
    IO.puts(Regex.run(regex, "xb!", capture: :all_but_first) === ["", "b"])
    IO.puts(Regex.run(regex, "xb!", capture: :none, return: :index) === [])
    IO.puts(Regex.run(regex, "x!", capture: :none) === nil)
    IO.puts(Regex.run(~r/x?/, "x", return: :index, offset: 1) === [{1, 0}])

    captures =
      Regex.run(observe("pattern", ~r/(é)(x)/u), observe("subject", "aéxéx"),
        capture: :first,
        return: :index,
        offset: observe("offset", 1),
        offset: observe("second offset", 4)
      )

    IO.puts(captures === [{1, 3}])
  end

  def invalid_offset do
    offset =
      case List.first(System.argv(), "interior") do
        "negative" -> -1
        "beyond" -> 20
        "largest" -> 2_147_483_647
        "wide" -> 2_147_483_648
        "large" -> 36_893_488_147_419_103_232
        _ -> 2
      end

    Regex.run(~r/é/u, "aéx", offset: offset)
  end

  def named_selection do
    regex = ~r/(?<word>[a-z]+)(?:-(?<suffix>[a-z]+))?/
    IO.puts(Regex.run(regex, "token", capture: :all_names) === ["", "token"])
    IO.puts(Regex.run(regex, "token", capture: [:word, "suffix", "absent"]) === ["token", "", ""])
    IO.puts(Regex.run(regex, "token", capture: ["word\0extra"]) === ["token"])

    indices = Regex.run(regex, "!!one-two", capture: ["suffix", :word, "absent"], return: :index)
    IO.puts(indices === [{6, 3}, {2, 3}, {-1, 0}])
    IO.puts(Regex.run(~r/x/, "x", capture: :all_names) === [])
    IO.puts(Regex.run(regex, "token", capture: []) === [])
    IO.puts(Regex.run(regex, "!!", capture: [:word]) === nil)
  end

  def duplicate_names do
    pattern = ~r/(?J)(?<same>a)|(?<same>b)/
    IO.inspect(Regex.run(pattern, "a", capture: :all_names))
    IO.inspect(Regex.run(pattern, "b", capture: :all_names))
    IO.inspect(Regex.run(pattern, "b", capture: [:same]))
    IO.inspect(Regex.named_captures(pattern, "b") === %{"same" => ""})
    IO.inspect(Regex.run(pattern, "c", capture: :all_names))
  end

  def named_maps do
    regex = ~r/(?<word>[a-z]+)(?:-(?<suffix>[a-z]+))?/

    IO.puts(Regex.named_captures(regex, "token") === %{"suffix" => "", "word" => "token"})
    IO.puts(Regex.named_captures(regex, "a!!one-two", return: :index, offset: 3) === %{
      "suffix" => {7, 3},
      "word" => {3, 3}
    })
    IO.puts(Regex.named_captures(regex, "token", return: :index) === %{
      "suffix" => {-1, 0},
      "word" => {0, 5}
    })
    IO.puts(Regex.named_captures(~r/x/, "x") === %{})
    IO.puts(Regex.named_captures(regex, "!!") === nil)
  end

  def dynamic_compile do
    source = observe("source", List.first(System.argv(), "word"))
    regex = Regex.compile!(source, "iu")
    %Regex{source: saved, opts: options} = regex
    IO.puts(saved === source)
    IO.puts(options === [:unicode, :ucp, :caseless])
    IO.puts(Regex.match?(regex, "WORD"))
    IO.puts(Regex.match?(Regex.compile!(source), "WORD"))

    interpolated = ~r/^#{source}$/i
    IO.puts(Regex.match?(interpolated, "WORD"))
    IO.puts(Regex.match?(interpolated, "XWORDX"))

    IO.puts(Regex.compile!(source, "E") === Regex.compile!(source, "E"))
    IO.puts(Regex.match?(Regex.compile!(<<0, ?x>>), <<0, ?x>>))
    IO.puts(Regex.match?(Regex.compile!(source, []), source))
    %Regex{opts: dotall} = Regex.compile!(".", "s")
    IO.puts(dotall === [:dotall, {:newline, :anycrlf}])
    %Regex{opts: supplied} = with_options = Regex.compile!(source, [:caseless, {:newline, :anycrlf}, :caseless])
    IO.puts(supplied === [:caseless, {:newline, :anycrlf}, :caseless])
    IO.puts(Regex.match?(with_options, "WORD"))
  end

  def invalid_dynamic_compile do
    Regex.compile!(List.first(System.argv(), "("))
  end

  def compile_result do
    {:ok, %Regex{source: "fixed"}} = Regex.compile("fixed")
    source = observe("compile input", List.first(System.argv(), "word"))

    case Regex.compile(source, [:caseless]) do
      {:ok, %Regex{source: saved, opts: [:caseless]} = regex} ->
        IO.puts(saved)
        IO.puts(Regex.match?(regex, "WORD"))

      {:error, {reason, position}} ->
        IO.puts(List.to_string(reason))
        IO.puts(position)
        IO.puts(caught_compile(source))
    end
  end

  defp caught_compile(source) do
    Regex.compile!(source)
    "compiled"
  catch
    :error, %Regex.CompileError{message: message} -> message
  end

  def dynamic_values do
    value =
      case List.first(System.argv(), "atom") do
        "atom" -> :café
        "nil" -> nil
        "integer" -> -123456789012345678901234567890
        "list" -> [?β, [?_], "word"]
        "record" -> %NativeInterpolationLabel{text: "foo"}
        text -> text
      end

    %Regex{source: source} = regex = ~r/^#{observe("interpolating", value)}$/
    IO.puts(source)
    IO.puts("value=#{value}")

    case value do
      nil -> IO.puts(Regex.match?(regex, ""))
      _ -> IO.puts(Regex.match?(regex, "#{value}"))
    end
  end

  def missing_conversion do
    "#{%NativeInterpolationMissing{text: "x"}}"
  end

  defp observe(name, value) do
    IO.puts(name)
    value
  end

  # Every function that matches can reach a limit of its regex, and a catch
  # gets the exception. The reason of erlang:error/1 stays as it is.
  def limits do
    long = "b aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaac"
    IO.puts(caught(fn text -> Regex.match?(~r/(*LIMIT_MATCH=1)(a+)+$/, text) end, "b"))
    IO.puts(caught(fn text -> Regex.match?(~r/(*LIMIT_MATCH=1)(a+)+$/, text) end, long))
    IO.puts(caught(fn text -> Regex.match?(~r/(*LIMIT_DEPTH=1)(a+)+$/, text) end, long))
    IO.puts(caught(fn text -> text =~ ~r/(*LIMIT_MATCH=1)(a+)+$/ end, long))
    IO.puts(caught(fn text -> Regex.run(~r/(*LIMIT_MATCH=1)(a+)+$/, text) == nil end, long))
    IO.puts(caught(fn text -> Regex.scan(~r/(*LIMIT_MATCH=1)(a+)+$/, text) == [] end, long))
    IO.puts(caught(fn text -> Regex.split(~r/(*LIMIT_MATCH=1)(a+)+$/, text) == [] end, long))
    IO.puts(caught(fn text -> Regex.replace(~r/(*LIMIT_MATCH=1)(a+)+$/, text, "") == "" end, long))
    IO.puts(caught(fn _text -> :erlang.error(:system_limit) end, long))
    # A scan without captures has no items, whatever it finds.
    IO.puts(length(Regex.scan(~r/a/, long, capture: :none)))
    IO.puts(Enum.count(Regex.scan(~r/a/, "bbb", capture: :none)))
    IO.puts(length(Regex.scan(~r/a/, "aab")))
  end

  defp caught(fun, text) do
    if fun.(text), do: "true", else: "false"
  catch
    :error, %SystemLimitError{message: message} -> message
    :error, reason when is_atom(reason) -> Atom.to_string(reason)
  end

  def bytes_only do
    IO.puts(<<0, ?x>> =~ <<0>>)
  end

  def jit do
    [pattern, repeated] = System.argv()
    IO.puts(Regex.match?(~r/^a$/, "b"))
    IO.puts(Regex.match?(~r/^a$/, "a"))
    IO.inspect(Regex.run(Regex.compile!(pattern), "abc"))
    IO.puts(Regex.match?(~r/^(a)+$/, repeated))
    IO.puts(caught(fn text -> Regex.match?(~r/(*LIMIT_MATCH=1)(a+)+$/, text) end, "baaaaaac"))
    IO.puts(caught(fn text -> Regex.match?(~r/(*LIMIT_DEPTH=1)^(a)$/, text) end, "a"))
    IO.puts(Regex.match?(~r/^a\Cb$/u, "axb"))
    IO.puts(Regex.match?(~r/(*LIMIT_HEAP=0)^(a|b)*c$/, "ac"))
    IO.inspect(Regex.run(~r/^(?:(?R)|a)b/, "ab"))
  end

  def selected_jit do
    [source, long] = System.argv()
    original = Regex.compile!(source)
    fast = make_jit(original)
    IO.puts(ExNative.Regex.match?(fast, "a"))
    IO.puts(caught(fn text -> Regex.match?(original, text) end, "a"))
    IO.puts(ExNative.Regex.match?(fast, "b"))
    IO.inspect(ExNative.Regex.run(fast, "a"))
    IO.inspect(ExNative.Regex.run(fast, "b"))
    IO.inspect(ExNative.Regex.jit(~r/^a\Cb$/u))
    IO.inspect(ExNative.Regex.jit(~r/a\/b/i))
    {:ok, repeated} = ExNative.Regex.jit(~r/(*LIMIT_DEPTH=1)^(a)+$/)
    IO.puts(ExNative.Regex.match?(repeated, long))
    IO.puts(ExNative.Regex.match?(~r/^(a)+$/ |> ExNative.Regex.jit!(), long <> long))
    IO.puts(caught(fn text -> ExNative.Regex.match?(repeated, text) end, long <> long))
    limited = ExNative.Regex.jit!(~r/(*LIMIT_MATCH=1)(a+)+$/)
    IO.puts(caught(fn text -> ExNative.Regex.match?(limited, text) end, "baaaaaac"))
    %{program: code} = fast
    restored = %{original | re_pattern: code}
    IO.puts(caught(fn text -> Regex.match?(restored, text) end, "a"))
  end

  defp make_jit(pattern) do
    ExNative.Regex.jit!(pattern)
  end

  def ordinary_actor do
    [source] = System.argv()
    pattern = Regex.compile!(source)
    IO.puts("compiled")
    IO.puts(Regex.match?(pattern, "a"))
  end
end
