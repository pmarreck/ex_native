defmodule NativeCleanup do
  def main do
    mode = List.first(System.argv(), "ok")

    result =
      try do
        IO.puts("body")
        :ready = if mode === "body-error" or mode === "both", do: :body_failed, else: :ready
        "returned"
      after
        IO.puts("cleanup")
        :clean = if mode === "cleanup-error" or mode === "both", do: :cleanup_failed, else: :clean
      end

    IO.puts(result)
  end

  def else_result do
    mode = List.first(System.argv(), "ok")
    label = "outer"

    result =
      try do
        label = "body"
        IO.puts(label)
        :ready = if mode === "body-error", do: :body_failed, else: :ready
        if mode === "else-error", do: {:wrong, label}, else: {:ok, label}
      else
        {:ok, value} ->
          IO.puts("else")
          IO.puts(label)
          value
      after
        IO.puts("cleanup")
      end

    IO.puts(result)
  end

  def rescued do
    mode = List.first(System.argv(), "ok")

    result =
      try do
        IO.puts("try")
        protected(mode)
      rescue
        CaseClauseError ->
          IO.puts("case rescue")
          "case handled"
        _ in [MatchError, WithClauseError] ->
          IO.puts("match rescue")
          "match handled"
        _ ->
          IO.puts("other rescue")
          "other handled"
      else
        :ready -> IO.puts("else"); "success"
      after
        IO.puts("cleanup")
      end

    IO.puts(result)
  end

  def explicit_raise do
    case List.first(System.argv(), "café") do
      "caught" ->
        value =
          try do
            raise "literal"
          rescue
            RuntimeError -> "recovered"
          after
            IO.puts("cleanup")
          end

        IO.puts(byte_size(value))

      "dynamic" ->
        raise(raise_message("evaluated"))

      message ->
        raise(RuntimeError, message: message)
    end
  end

  def rescued_value do
    message = List.first(System.argv(), "café")

    result =
      try do
        case message do
          "success" -> :unraised
          "math" -> div(9, divisor(message))
          _ -> raise(raise_message(message))
        end
      rescue
        error in RuntimeError ->
          %RuntimeError{message: text} = error
          IO.puts(error === %RuntimeError{message: text})
          {:recovered, text}

        error in ArithmeticError ->
          %ArithmeticError{message: text} = error
          IO.puts(error === %ArithmeticError{})
          {:recovered, text}
      after
        IO.puts("cleanup")
      end

    case result do
      :unraised -> IO.puts("no error")
      {:recovered, text} -> IO.puts(text)
    end
  end

  def caught_throw do
    mode = List.first(System.argv(), "skip")

    result =
      try do
        case mode do
          "normal" -> :ordinary
          "raise" -> raise "raised"
          "miss" -> throw_atom(:miss)
          "retry" -> throw_atom(:retry)
          _ -> throw_atom(:skip)
        end
      rescue
        _ ->
          IO.puts("rescue")
          :rescued
      catch
        :throw, reason when reason === :skip ->
          IO.puts("catch skip")
          :skipped

        :retry ->
          IO.puts("catch retry")
          :retrying
      else
        :ordinary ->
          IO.puts("else")
          :returned
      after
        IO.puts("cleanup")
        if mode === "cleanup", do: throw_atom(:cleanup)
      end

    IO.puts(result)
  end

  def caught_payload do
    mode = List.first(System.argv(), "partial")

    try do
      case mode do
        "partial" -> throw_payload(<<5::3, 2::2>>)
        "tuple" -> throw_payload({:tag, <<1, 2>>})
        "binary" -> throw_payload(<<0, 255, 128>>)
        "miss" -> throw_payload({:other, <<0, 255>>})
        text -> throw_payload(text)
      end
    catch
      <<kind::3, tail::bitstring-size(2)>> when kind === 5 -> IO.puts(bit_size(tail))
      {:tag, <<first, second>>} -> IO.puts(first + second)
      <<0, 255, last>> -> IO.puts(last)
      text when is_binary(text) -> IO.puts(text)
    end

    try do
      throw(:after_payload)
    catch
      :after_payload -> IO.puts("atom")
    end
  end

  def caught_exit do
    mode = List.first(System.argv(), "exit")

    result =
      try do
        case mode do
          "exit" -> exit_payload({:retry, <<5::3, 2::2>>})
          "throw" -> throw_payload("retry")
          "miss" -> exit_payload({:unmatched, <<0, 255>>})
          "raise" -> raise "raised"
          _ -> :ordinary
        end
      rescue
        RuntimeError -> "rescued"
      catch
        :exit, {:retry, <<kind::3, _tail::2>>} when kind === 4 -> "wrong guard"
        "retry" -> "caught throw"
        :exit, {:retry, <<kind::3, tail::2>>} when kind === 5 ->
          IO.puts(tail)
          "caught exit"
      else
        :ordinary -> "else"
      after
        IO.puts("cleanup")
        if mode === "override", do: exit_payload({:shutdown, 47})
      end

    IO.puts(result)
  end

  def terminates do
    case List.first(System.argv(), "normal") do
      "normal" -> exit(:normal)
      "shutdown" -> exit(:shutdown)
      "other reason" -> exit({:shutdown, :later})
      "timeout" -> exit(:timeout)
      "unexpected" -> exit(<<0, 255, 3::2>>)
      status -> exit({:shutdown, String.to_integer(status)})
    end
  end

  defp exit_payload(reason), do: exit(reason)

  defp throw_payload(reason), do: throw(reason)

  defp throw_atom(reason) do
    IO.puts(reason)
    throw(reason)
  end

  defp raise_message(message) do
    IO.puts(message)
    message
  end

  defp divisor("math"), do: 0
  defp divisor(_), do: 1

  defp protected("case"), do: only_ok(List.first(System.argv(), "ok"))
  defp protected("match"), do: "ok" = List.first(System.argv(), "ok")
  defp protected("cond"), do: only_truthy(List.first(System.argv(), "ok"))
  defp protected("else-error"), do: :unexpected
  defp protected(_), do: :ready

  defp only_ok(input) do
    case input do
      "ok" -> :ready
    end
  end

  defp only_truthy(input) do
    cond do
      input === "ok" -> :ready
    end
  end

  def argument_error do
    error = ArgumentError.exception(message: raise_message("keyword message"))
    %ArgumentError{message: message} = error
    IO.puts(message)
    IO.puts(ArgumentError.exception([]).message)
    IO.puts(ArgumentError.exception("binary message").message)

    try do
      :erlang.error(error)
    rescue
      ArgumentError -> IO.puts("caught error")
    end
  end

  def rescued_match_terms do
    [kind, layout] = System.argv()
    payload = if layout == "tuple", do: {:lost, 12, "word"}, else: "bad"

    try do
      match_probe(kind, payload)
      IO.puts("normal")
    rescue
      error in CaseClauseError ->
        %CaseClauseError{term: term} = error
        IO.puts(term === payload)
        IO.puts(Exception.message(error))

      error in MatchError ->
        %MatchError{term: term} = error
        IO.puts(term === payload)
        IO.puts(Exception.message(error))

      error in TryClauseError ->
        %TryClauseError{term: term} = error
        IO.puts(term === payload)
        IO.puts(Exception.message(error))
    after
      IO.puts("outer cleanup")
    end
  end

  defp match_probe("case", value) do
    case observed_value(value) do
      "ok" -> :ready
    end
  end

  defp match_probe("assignment", value), do: "ok" = observed_value(value)

  defp match_probe("else", value) do
    try do
      observed_value(value)
    else
      "ok" -> :ready
    after
      IO.puts("inner cleanup")
    end
  end

  defp match_probe("normal", value), do: observed_value(value)

  defp observed_value(value) do
    IO.puts("evaluated value")
    value
  end

  def uncaught_argument_error do
    raise ArgumentError, message: raise_message("bad argument")
  end
end
