defmodule SdkCapabilities do
  def main do
    [word] = System.argv()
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
end
