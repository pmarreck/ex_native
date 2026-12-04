defmodule NativeIOStreamContract do
  def constructors do
    for %IO.Stream{device: device, raw: raw, line_or_bytes: width} <- [
          IO.stream(), IO.stream(2), IO.stream(:stderr, :line),
          IO.binstream(), IO.binstream(3), IO.binstream(:stderr, 4)
        ] do
      IO.inspect({device, raw, width})
    end

    IO.inspect(IO.stream() === IO.stream(:stdio, :line))
    IO.inspect(IO.binstream() === IO.binstream(:stdio, :line))
  end

  def text do
    stream = IO.stream()
    IO.inspect(Enum.take(stream, 1))
    IO.inspect(Enum.to_list(stream))
  end

  def binary do
    IO.inspect(Enum.to_list(IO.binstream(:stdio, 2)), binaries: :as_binaries)
  end

  def suspended do
    stream = IO.stream(1)
    reducer = fn piece, _ -> {:suspend, piece} end
    {:suspended, first, resume} = Enumerable.reduce(stream, {:cont, nil}, reducer)
    {:suspended, second, stop} = resume.({:cont, nil})
    {:halted, :done} = stop.({:halt, :done})
    IO.inspect({first, second, Enum.to_list(stream)})
  end

  def collect do
    characters = Enum.into(["λ", "!"], IO.stream())
    bytes = Enum.into([<<233>>, <<33>>], IO.binstream())
    IO.inspect({characters.raw, bytes.raw})
  end

  def error do
    Enum.to_list(IO.binstream(:stdio, 1))
  rescue
    failure in IO.StreamError ->
      %IO.StreamError{reason: reason} = failure
      IO.inspect({reason, Exception.message(failure)})
  end
end
