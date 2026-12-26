defmodule ExUnit.Assertions do
  # Capture the argument separately so a failed callback can report its
  # input without running the argument's side effects a second time.
  defmacro assert({{:., _, [_]} = target, meta, [arg]} = expression) do
    input = quote do: input
    call = {target, meta, [input]}
    source = {:assert, [], [display(expression)]}

    args =
      if literal(arg) do
        :ex_unit_no_meaningful_value
      else
        [input]
      end

    quote do
      unquote(input) = unquote(arg)
      value = unquote(call)

      if value do
        value
      else
        raise ExUnit.AssertionError,
          message: "Expected truthy, got #{inspect(value)}",
          args: unquote(args),
          expr: unquote(Macro.escape(source))
      end
    end
  end

  defmacro assert({op, meta, [a, b]} = expression)
           when op == :== or op == :in or op == :=~ do
    test = {op, meta, [quote(do: left), quote(do: right)]}
    source = {:assert, line(meta), [display(expression)]}
    message = "Assertion with #{Atom.to_string(op)} failed"

    quote do
      left = unquote(a)
      right = unquote(b)

      if unquote(test) do
        true
      else
        raise ExUnit.AssertionError,
          message: unquote(message),
          left: left,
          right: right,
          expr: unquote(Macro.escape(source))
      end
    end
  end

  defmacro assert_received(pattern), do: positive(pattern, nil, :assert_received, 0)
  defmacro assert_received(pattern, message), do: positive(pattern, message, :assert_received, 0)
  defmacro assert_receive(pattern), do: timed(pattern, nil, nil)
  defmacro assert_receive(pattern, timeout), do: timed(pattern, timeout, nil)
  defmacro assert_receive(pattern, timeout, message), do: timed(pattern, timeout, message)
  defmacro refute_received(pattern), do: negative(pattern, nil)
  defmacro refute_received(pattern, message), do: negative(pattern, message)

  # Literal arguments already appear in the expression in the failure report.
  defp literal([]), do: true
  defp literal([head | tail]), do: literal(head) and literal(tail)
  defp literal({left, right}), do: literal(left) and literal(right)
  defp literal({:{}, _, elements}), do: literal(elements)
  defp literal({:%{}, _, entries}), do: literal(entries)
  defp literal({:%, _, [name, map]}), do: literal(name) and literal(map)
  defp literal({:__aliases__, _, parts}), do: literal(parts)
  defp literal(value), do: is_atom(value) or is_number(value) or is_binary(value)

  # Include the entire message in the match without moving a guard inside it.
  defp capture({:when, meta, [pattern, guard]}, whole) do
    {:when, meta, [capture(pattern, whole), guard]}
  end

  defp capture(pattern, whole), do: {:=, [], [pattern, whole]}

  # Resolve the timeout once, before looking for a matching message.
  # A nil argument reads the ExUnit application setting at run time.
  defp timed(pattern, timeout, message) do
    wait = quote do: wait
    body = positive(pattern, message, :assert_receive, wait)

    quote generated: true do
      requested = unquote(timeout)
      unquote(wait) =
        case requested do
          nil -> Application.fetch_env!(:ex_unit, :assert_receive_timeout)
          ms when is_integer(ms) and ms >= 0 -> ms
          _ ->
            raise ArgumentError, "timeout must be a non-negative integer, got: #{inspect(requested)}"
        end

      unquote(body)
    end
  end

  defp positive(pattern, message, name, timeout) do
    {bound, pins} = names(pattern, {[], []})
    whole = quote do: received
    clause = capture(pattern, whole)
    result = {:{}, [], [whole | bound]}
    failure = miss(pattern, pins, message, name, timeout)

    quote do
      unquote(result) =
        receive do
          unquote(clause) -> unquote(result)
        after
          unquote(timeout) -> unquote(failure)
        end

      unquote(whole)
    end
  end

  defp negative(pattern, message) do
    whole = quote do: received
    # Unlike assert_received, refute_received expects a plain pattern.
    clause = {:=, [], [pattern, whole]}

    reason =
      message ||
        quote do
          "Unexpectedly received message #{inspect(unquote(whole))} (which matched #{unquote(Macro.to_string(pattern))})"
        end

    quote do
      receive do
        unquote(clause) -> ExUnit.Assertions.flunk(unquote(reason))
      after
        0 -> false
      end
    end
  end

  # Pattern variables escape through the receive result. Pins refer to
  # the caller's bindings and must never be rebound by that assignment.
  defp names({:when, _, [pattern, _]}, acc), do: names(pattern, acc)
  defp names({:@, _, _}, acc), do: acc

  # A bitstring specifier can use existing bindings, including explicit
  # pins in size expressions. Only its value can introduce new variables.
  defp names({:"::", _, [value, spec]}, {bound, pins}) do
    {_, pins} = names(spec, {[], pins})
    names(value, {bound, pins})
  end

  defp names({:^, _, [{name, _, context} = var]}, {bound, pins}) do
    key = {name, context}
    {bound, [{key, var} | remove_pin(key, pins)]}
  end

  defp names({:_, _, _}, acc), do: acc

  defp names({name, _, context} = var, {bound, pins}) when is_atom(name) and is_atom(context) do
    {[var | bound], pins}
  end

  defp names({_, _, args}, acc) when is_list(args), do: names(args, acc)
  defp names({a, b}, acc), do: names(a, names(b, acc))
  defp names([first | rest], acc), do: names(first, names(rest, acc))
  defp names(_, acc), do: acc
  # Preserve only line numbers on the expression displayed in an error.
  # The pattern for mailbox diagnostics retains the full source positions.
  defp display({name, meta, args}) when is_list(meta) do
    {display(name), line(meta), display(args)}
  end

  defp display({first, second}), do: {display(first), display(second)}
  defp display([first | rest]), do: [display(first) | display(rest)]
  defp display(other), do: other

  defp line([{:line, n} | _]), do: [line: n]
  defp line([_ | rest]), do: line(rest)
  defp line([]), do: []

  defp remove_pin(_, []), do: []
  defp remove_pin(key, [{key, _} | rest]), do: rest
  defp remove_pin(key, [first | rest]), do: [first | remove_pin(key, rest)]

  defp miss(pattern, pins, message, name, timeout) when message == nil or message == false do
    context = pin_context(pins)
    note = pin_text(pins)
    expression = {name, [], [display(pattern)]}

    quote do
      {:messages, messages} = Process.info(self(), :messages)
      total = length(messages)
      shown = Enum.take(messages, -10)

      report =
        case total do
          0 -> "The process mailbox is empty."
          1 -> "Showing 1 of 1 message in the mailbox"
          _ -> "Showing #{length(shown)} of #{total} messages in the mailbox"
        end

      raise ExUnit.AssertionError,
        message: "Assertion failed, no matching message after #{unquote(timeout)}ms\n#{unquote(note)}#{report}",
        context: {:mailbox, unquote(context), shown},
        left: unquote(Macro.escape(pattern)),
        expr: unquote(Macro.escape(expression))
    end
  end

  defp miss(_, _, message, _, _) do
    quote do
      ExUnit.Assertions.flunk(unquote(message))
    end
  end

  defp pin_context([]), do: []
  defp pin_context([{key, var} | rest]), do: [{Macro.escape(key), var} | pin_context(rest)]

  defp pin_text([]), do: ""

  defp pin_text(pins) do
    quote do
      "The following variables were pinned:\n#{unquote(lines(pins))}"
    end
  end

  defp lines([]), do: ""

  defp lines([{{name, _}, var} | rest]) do
    quote do
      "  #{unquote(Atom.to_string(name))} = #{inspect(unquote(var))}\n#{unquote(lines(rest))}"
    end
  end
end
