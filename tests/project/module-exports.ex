defmodule Api do
  def echo(x), do: x
end

defmodule EmptyModule do
end

defmodule ProbeExports do
  def probe(module) do
    IO.inspect({module, function_exported?(module, :module_info, 0),
                function_exported?(module, :module_info, 1),
                function_exported?(module, :echo, 1)})
  end

  def run do
    probe(Api)
    probe(:Api)
    probe(EmptyModule)
    probe(NotCompiledHere)
    probe(:erlang)
    Enum.each([Api, :Api, EmptyModule, NotCompiledHere, :erlang], fn m -> probe(m) end)
  end
end
