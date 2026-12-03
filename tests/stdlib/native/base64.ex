defmodule ErlangBase64Contract do
  def main do
    IO.inspect(:base64.encode("alphabet"))
    IO.inspect(:base64.encode(<<251, 239>>, %{mode: :urlsafe, padding: false}))
    IO.inspect(:base64.encode_to_string([251, 239]))
    IO.inspect(:base64.encode_to_string("abc", %{padding: false}))
    IO.inspect(:base64.decode("YWxwaGFiZXQ="))
    IO.inspect(:base64.decode("--8", %{mode: :urlsafe, padding: false}))
    IO.inspect(:base64.decode_to_string([89, 81, 61, 61]))
    IO.inspect(:base64.decode_to_string("YWJj", %{padding: false}))
    IO.inspect(:base64.mime_decode("Y!=Q=\n"))
    IO.inspect(:base64.mime_decode("--8!", %{mode: :urlsafe, padding: false}))
    IO.inspect(:base64.mime_decode_to_string("Y!=Q=\n"))
    IO.inspect(:base64.mime_decode_to_string([89, 81], %{padding: false}))
    IO.inspect(missing_padding())
    IO.inspect(malformed_arithmetic())
    IO.inspect(malformed_arithmetic_rescue())
    :ok
  end

  defp malformed_arithmetic do
    try do
      :base64.decode("AA!=")
    catch
      :error, :badarith -> :badarith
    end
  end

  defp malformed_arithmetic_rescue do
    try do
      :base64.decode("A=", %{padding: false})
    rescue
      ArithmeticError -> :arithmetic_error
    end
  end

  defp missing_padding do
    try do
      :base64.decode("YQ")
    catch
      :error, :missing_padding -> :missing_padding
    end
  end
end
