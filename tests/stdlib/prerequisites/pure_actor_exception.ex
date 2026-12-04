defmodule NativePureActorExceptionContract do
  def main do
    payload = %{nested: %{count: 7}}
    verify_error(payload)
    :ok
  end

  defp verify_error(payload) do
    :erlang.error(%KeyError{key: :missing, term: payload})
  rescue
    error in KeyError ->
      case error do
        %KeyError{key: :missing, term: ^payload} -> :ok
        _ -> :erlang.error(:unexpected_key_error)
      end
  end
end
