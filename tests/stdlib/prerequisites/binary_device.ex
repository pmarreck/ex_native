defmodule NativeBinaryDeviceContract do
  def main do
    observation(:default, fn -> IO.binwrite(<<0, 255, 1>>) end)
    observation(:nested, fn -> IO.binwrite([65, [0, <<128>>, []] | <<66>>]) end)
    observation(:stdout_alias, fn -> IO.binwrite(:standard_io, [255, <<195, 169>>]) end)
    observation(:stderr_alias, fn -> IO.binwrite(:stderr, [66, 0, 255]) end)
    observation(:raw_stdout, fn -> :file.write(:standard_io, <<1, 255, 0>>) end)
    observation(:raw_stderr, fn -> :file.write(:standard_error, [67, [255] | <<0>>]) end)
    observation(:raw_invalid_integer, fn -> :file.write(:standard_io, [256]) end)
    observation(:raw_invalid_atom, fn -> :file.write(:standard_io, :bad) end)
    observation(:raw_invalid_tail, fn -> :file.write(:standard_io, [65 | :bad]) end)
    observation(:raw_invalid_bits, fn -> :file.write(:standard_error, <<1::1>>) end)
    observation(:public_invalid_integer, fn -> IO.binwrite([256]) end)
    observation(:public_invalid_tail, fn -> IO.binwrite([65 | :bad]) end)
    observation(:public_invalid_atom, fn -> apply(IO, :binwrite, [:bad]) end)
    observation(:public_invalid_bits, fn -> apply(IO, :binwrite, [<<1::1>>]) end)
    IO.inspect({:public_unknown_device, unknown_device()})
  end
  def bare, do: IO.binwrite(<<255>>)

  defp unknown_device do
    IO.binwrite(:exnative_binary_no_such_device, "X")
  catch
    :error, :arguments -> :arguments
  end

  defp observation(label, operation) do
    IO.inspect({label, operation.()})
  rescue
    error in [ArgumentError, FunctionClauseError] ->
      IO.inspect({label, error.__struct__, Exception.message(error)})
  end
end
