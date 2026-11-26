defmodule NativeBinaryBranchClosure do
  defmacrop dispatch(tag) do
    quote do
      case unquote(tag) do
        "left" -> fn -> raise("failure") end
        "café" -> fn -> raise("failure") end
      end
    end
  end

  def direct(tag), do: case(tag, do: ("left" -> fn -> raise("failure") end; "café" -> fn -> raise("failure") end))
  def reversed(tag), do: case(tag, do: ("café" -> fn -> raise("failure") end; "left" -> fn -> raise("failure") end))
  def shared_prefix(tag), do: case(tag, do: ("left" -> fn -> raise("failure") end; "leaf" -> fn -> raise("failure") end))
  def expanded(tag), do: dispatch(tag)

  def main do
    [style, tag] = System.argv()

    callback =
      case style do
        "direct" -> direct(tag)
        "reversed" -> reversed(tag)
        "expanded" -> expanded(tag)
        "shared_prefix" -> shared_prefix(tag)
      end

    {pid, reference} = spawn_monitor(callback)

    receive do
      {:DOWN, ^reference, :process, ^pid,
       {%RuntimeError{message: "failure"}, [{__MODULE__, name, 0, [file: _, line: line, error_info: _]}]}}
      when is_integer(line) ->
        IO.puts(name)
        IO.puts(line)
    after
      1000 -> raise "expected failure frame"
    end
  end
end
