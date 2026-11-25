defmodule NativeBadFunction do
  def caught do
    [mode, word] = System.argv()

    try do
      if mode == "rescue" do
        try do
          IO.puts(invoke(mode, word))
        rescue
          error in BadFunctionError ->
            IO.puts(inspect(error))
            IO.puts(Exception.message(error))
        end
      else
        try do
          IO.puts(invoke(mode, word))
        catch
          :error, {:badfun, {:invalid, ^word} = term} ->
            IO.puts(inspect(term))
        end
      end
    after
      IO.puts("cleanup")
    end
  end

  def monitored do
    [mode, word] = System.argv()
    {pid, ref} = spawn_monitor(__MODULE__, :wrapped, [mode, word])

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {{:badfun, {:invalid, ^word}},
        [{__MODULE__, :invoke, 2, [file: _, line: origin]},
         {__MODULE__, :wrapped, 2, [file: _, line: caller]}]}}
      when is_integer(origin) and is_integer(caller) ->
        IO.puts(origin)
        IO.puts(caller)

      {:DOWN, ^ref, :process, ^pid, :normal} ->
        IO.puts("normal")
    after
      1000 -> raise "missing the invalid function exit"
    end
  end

  def wrapped(mode, word) do
    result = invoke(mode, word)
    IO.puts(result)
  end

  def invoke(mode, word) do
    target = if mode == "valid", do: &:erlang.integer_to_binary/1, else: {:invalid, word}
    target.(27)
  end
end
