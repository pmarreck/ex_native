defmodule ExNativeEtfBinaryWorker do
  @compile {:no_warn_undefined, ExNative.ETF}

  def main, do: ExNative.ETF.serve_binary(&append_marker/1)
  defp append_marker(bytes), do: <<bytes::binary, 0, 255>>
end
