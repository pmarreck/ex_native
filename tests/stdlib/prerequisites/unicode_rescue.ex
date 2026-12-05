defmodule NativeUnicodeRescueContract do
  def main do
    path_errors()
    conversion_errors()
    for mode <- [:binary, :charlist, :raised, :shaped_binary] do
      IO.inspect({mode, shared_rescue(mode)})
      IO.inspect({mode, shared_catch(mode)})
    end

    IO.puts("complete")
  end

  def bare do
    outcome =
      try do
        _ = Path.relative([47, <<97, 255>>])
        :unexpected_success
      rescue
        error in UnicodeConversionError ->
          "a" = error.encoded
          "invalid encoding starting at <<255>>" = error.message
          :ok
      end

    :ok = outcome
  end

  defp path_errors do
    observe(:path_invalid, fn -> Path.relative([47, <<97, 255, 120>>, 98]) end)
    observe(:path_incomplete, fn -> Path.relative([47, "a", <<195>>]) end)
    observe(:path_point, fn -> Path.relative([47, 97, 1_114_112, 98]) end)
    observe(:path_split_valid, fn -> Path.relative([47, "a", <<195>>, <<169, 255>>]) end)
    observe(:path_split_invalid, fn -> Path.relative([47, "a", <<240, 159>>, <<146>>, <<255>>]) end)
    observe(:path_join, fn -> Path.join("base", [47, "a", <<255>>]) end)
    observe(:path_join_left, fn -> Path.join([<<97, 255>>], "tail") end)
    observe(:path_join_many, fn -> Path.join(["base", [47, "a", <<255>>], "tail"]) end)
    observe(:path_join_one, fn -> Path.join([[<<97, 255>>]]) end)
  end

  defp conversion_errors do
    observe(:string, fn -> String.to_charlist(<<97, 195, 169, 255, 120>>) end)
    observe(:empty_prefix, fn -> String.to_charlist(<<255>>) end)
    observe(:string_incomplete, fn -> String.to_charlist(<<97, 195>>) end)
    observe(:list_binary, fn -> List.to_string([<<97, 255>>, 98]) end)
    observe(:list_charlist, fn -> List.to_charlist([<<97, 255>>, 98]) end)
    observe(:nested_binary, fn -> List.to_string(["a", [<<195>>, <<169, 255>>]]) end)
    observe(:nested_charlist, fn -> List.to_charlist(["a", [<<195>>, <<169, 255>>]]) end)
    observe(:interrupted, fn -> List.to_charlist(["a", <<195>>, 97]) end)
    observe(:env_name, fn -> System.get_env(<<97, 255>>) end)
  end

  defp observe(label, body) do
    IO.inspect({label, fields(body)})
  end

  defp fields(body) do
    {:ok, body.()}
  rescue
    error in UnicodeConversionError ->
      {:conversion, error.encoded, error.message}
  end

  defp shared_rescue(mode) do
    shared_error(mode)
  rescue
    error in UnicodeConversionError -> {:rescued, error.encoded, error.message}
  end

  defp shared_catch(mode) do
    shared_error(mode)
  catch
    :error, %UnicodeConversionError{encoded: encoded, message: message} ->
      {:caught, encoded, message}
  end

  defp shared_error(mode) do
    case mode do
      :binary -> Path.relative([47, "a", <<255>>])
      :charlist -> String.to_charlist(<<97, 255>>)
      :raised -> :erlang.error(%UnicodeConversionError{encoded: :explicit, message: "custom"})
      :shaped_binary -> List.to_string([97, <<255>> | "rest"])
    end
  end
end
