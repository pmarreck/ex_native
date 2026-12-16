defmodule NativeRaiseProfiles do
  def fail do
    raise ArgumentError, "bad argument"
  end

  def actor do
    case System.argv() do
      [] -> fail()
      ["child"] -> monitor_child()
    end
  end

  defp monitor_child do
    {pid, ref} = spawn_monitor(__MODULE__, :fail, [])

    receive do
      {:DOWN, ^ref, :process, ^pid, {%ArgumentError{message: message}, _trace}} ->
        IO.puts("parent received: " <> message)
    end
  end
end
