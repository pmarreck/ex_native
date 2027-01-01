defmodule SdkCapabilities do
  def main do
    [word] = System.argv()
    bytes = <<0, word::binary, 255>>
    IO.inspect({:binary.copy(bytes), :binary.copy(bytes, 0), :binary.copy(word, 2)})
    regex(word)
    flag = word == "missing"
    IO.inspect({:erlang.xor(flag, false), :erlang.and(flag, true), :erlang.or(flag, false)})
    operand = if flag, do: :missing, else: true

    try do
      IO.inspect(:erlang.and(false, operand))
    rescue
      ArgumentError -> IO.puts("invalid boolean")
    end

    IO.inspect({Code.ensure_loaded?(__MODULE__), Code.ensure_loaded?(AbsentExample)})
    IO.puts(Exception.format_mfa(__MODULE__, :main, 0))
    IO.puts(Exception.format_mfa(__MODULE__, :"quoted name", 2))

    stream =
      Stream.resource(
        fn -> 0 end,
        fn n -> {if(flag, do: :missing, else: [n]), n + 1} end,
        fn _ -> IO.puts("stream closed") end
      )

    try do
      IO.inspect(Enum.take(stream, 1))
    rescue
      e in Protocol.UndefinedError -> IO.inspect({e.protocol, e.value})
    end
  end

  defp regex(word) do
    IO.inspect(Regex.version())
    subject = <<"PréS", word::binary>>
    IO.inspect(Regex.run(~r/É./iu, subject, return: :index))
    IO.inspect(Regex.run(~r/^(p)([a-z]+)/i, subject))
    IO.inspect({:erlang.system_info(:endian), System.endianness()})
    pattern = ~r/(?<start>p)(?<rest>[a-z]+)/i
    IO.inspect({Regex.source(pattern), Regex.opts(pattern), Regex.names(pattern)})
    IO.inspect(Regex.run(pattern, word, capture: [:rest, :start], return: :index))
    IO.inspect(Regex.named_captures(pattern, word))
    IO.inspect(Regex.scan(~r/([aeiou])/u, word, capture: :all_but_first))
    IO.inspect(Regex.split(~r/[aeiou]/, word, include_captures: true))
    IO.puts(Regex.escape(<<"a+b.", word::binary, 0xC3, 0xA9>>))
    IO.puts(Regex.replace(pattern, word, "[\\2]"))
    IO.puts(Regex.replace(~r/([aeiou])/, word, fn _, vowel -> <<vowel::binary, "!">> end))

    try do
      IO.puts(Regex.source(Regex.compile!(<<"(", word::binary>>)))
    rescue
      e in Regex.CompileError -> IO.puts(Exception.message(e))
    end
  end
end
