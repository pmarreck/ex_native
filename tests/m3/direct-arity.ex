defmodule NativeDirectArity do
  def main do
    [mode, value] = System.argv()
    try do
      IO.puts(receiver(mode).(argument(value)))
    after
      IO.puts("cleanup")
    end
  end

  def rescue_error do
    [mode, value] = System.argv()
    try do
      if mode == "apply" do
        apply(&__MODULE__.one/1, [])
      else
        receiver(mode).(argument(value))
      end
    rescue
      error in BadArityError ->
        IO.puts(inspect(error))
        IO.puts(Exception.message(error))
    end
  end

  def catch_error do
    [mode, value] = System.argv()
    try do
      if mode == "apply" do
        apply(&__MODULE__.one/1, [])
      else
        receiver(mode).(argument(value))
      end
    catch
      :error, {:badarity, {function, args}} ->
        IO.puts(inspect({function, args}))
    end
  end

  def monitored do
    [mode, value] = System.argv()
    {pid, ref} = spawn_monitor(__MODULE__, :invoke, [mode, value])

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {{:badarity, {function, args}},
        [{__MODULE__, :invoke, 2, [file: _, line: line]}]}}
      when is_integer(line) ->
        IO.puts(inspect({function, args}))
        IO.puts(line)

      {:DOWN, ^ref, :process, ^pid, :normal} ->
        IO.puts("normal")
    after
      1000 -> raise "missing the invalid arity exit"
    end
  end

  def invoke("apply", _value), do: apply(&__MODULE__.one/1, [])
  def invoke(mode, value), do: receiver(mode).(argument(value))

  defp receiver(mode) do
    IO.puts("receiver")
    if mode == "valid", do: &__MODULE__.one/1, else: &__MODULE__.zero/0
  end

  defp argument(value) do
    IO.puts("argument")
    value
  end

  def one(value), do: value
  def zero, do: "zero"
end
