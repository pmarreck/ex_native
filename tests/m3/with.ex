defmodule NativeWithRecord do
  @enforce_keys [:host]
  defstruct host: nil, data: %{value: 42}
end

defmodule NativeWith do
  def main do
    IO.puts(work(List.first(System.argv(), "ok"), :denied))
    IO.puts(no_else(List.first(System.argv(), "ok")) === :denied)
  end

  def nested do
    label = "outer"

    result =
      with {:ok, captured} <-
             (
               tagged = {List.first(System.argv(), :ok), label = observed("inner")}
               IO.puts(label)
               tagged
             ),
           {:ok, detail} <-
             (
               tagged = {:ok, note = observed("note")}
               IO.puts(note)
               tagged
             ),
           IO.puts(step = "step"),
           {:ok, assigned} = {:ok, copied = "copied"} do
        IO.puts(label)
        IO.puts(captured)
        IO.puts(detail)
        IO.puts(step)
        IO.puts(assigned)
        IO.puts(copied)
        detail
      else
        {_, _} -> label
      end

    IO.puts(result)
    IO.puts(label)
  end

  def unmatched_else do
    IO.puts("before")

    case System.argv() do
      ["non-tail", value] -> IO.puts(framed_else({:payload, value}, {:payload, "retry"}))
      ["matched", value] -> IO.puts(framed_else({:ok, value}, {:payload, "retry"}))
      _ ->
        with :ok <- identity(:bad) do
          "unexpected success"
        else
          :other -> "unexpected else"
        end
    end
  end

  defp framed_else(input, retry) do
    result =
      with {:ok, value} <- input do
        value
      else
        ^retry -> "retried"
      end

    IO.puts("after with")
    result
  end

  def bad_assignment do
    IO.puts("before")

    with :ok <- identity(:ok),
         {:ok, _value} = identity(:bad) do
      "unexpected success"
    else
      _ -> "unexpected else"
    end
  end

  def struct_patterns do
    record = struct(NativeWithRecord)
    %NativeWithRecord{host: nil, data: %{value: 42}} = record
    expected = URI

    value =
      case List.first(System.argv(), "uri") do
        "uri" -> struct(URI)
        "record" -> record
        "map" -> %{__struct__: :custom, host: "site"}
        "tag" -> %{__struct__: :custom}
        "nonatom" -> %{__struct__: "custom", host: "site"}
        _ -> %{host: "site"}
      end

    output =
      with %module{host: _} = tagged <- value do
        case tagged do
          %^expected{} -> :pinned
          %_{} -> module
        end
      else
        %_{} -> :tag_only
        _ -> :ordinary_map
      end

    IO.puts(output)
  end

  def rescued_term do
    argument = List.first(System.argv(), "atom")

    if argument == "unhandled" do
      require_true(46)
    else
      try do
        term = case argument do
          "atom" -> :denied
          _ -> {:denied, argument}
        end
        require_true(term)
      rescue
        error in WithClauseError ->
          %WithClauseError{term: value} = error
          IO.puts(value === :denied)
          IO.puts(value === {:denied, argument})
          IO.puts(Exception.message(error))
      end
    end
  end

  defp require_true(term) do
    with true <- term do
      :ok
    else
      false -> :false_value
    end
  end

  defp work(argument, fallback) do
    with {:ok, number} <- read(argument),
         IO.puts("after read"),
         {:ok, copied} = wrap(number),
         {:ok, accepted} when accepted > 5 <- inspected(copied) do
      accepted
    else
      ^fallback -> "denied"
      {:ok, _} -> "guard failed"
    end
  end

  defp no_else(argument) do
    with {:ok, number} <- read(argument), do: number
  end

  defp read("ok"), do: {:ok, 7}
  defp read("low"), do: {:ok, 1}
  defp read(_), do: :denied

  defp wrap(value), do: {:ok, value}
  defp identity(value), do: value

  defp observed(value) do
    IO.puts(value)
    value
  end

  defp inspected(value) do
    IO.puts("after assignment")
    {:ok, value}
  end
end
