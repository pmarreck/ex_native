defmodule ExNative.Frontend.Erlang.Shapes do
  @moduledoc false
  # Recognizes the Core Erlang shapes the OTP compiler generates for
  # constructs that Elixir expresses directly: function-head and case
  # failures, short-circuit operators, receive loops, and NIF stubs.

  def line_meta(node) do
    case Enum.find(:cerl.get_ann(node), &line?/1) do
      {line, column} -> [line: line, column: column]
      line when is_integer(line) -> [line: line]
      nil -> []
    end
  end

  defp line?(line) when is_integer(line), do: true
  defp line?({line, column}) when is_integer(line) and is_integer(column), do: true
  defp line?(_), do: false

  # Functions the runtime implements natively keep a small stub body that
  # calls erlang:nif_error/1.
  def nif_stub?(fun) do
    calls =
      :cerl_trees.fold(
        fn node, count ->
          if remote_call?(node, :erlang, [:nif_error, :load_nif]), do: count + 1, else: count
        end,
        0,
        :cerl.fun_body(fun)
      )

    calls > 0 and :cerl_trees.size(fun) < 40
  end

  defp remote_call?(node, module, names) do
    :cerl.type(node) == :call and :cerl.is_c_atom(:cerl.call_module(node)) and
      :cerl.is_c_atom(:cerl.call_name(node)) and :cerl.atom_val(:cerl.call_module(node)) == module and
      :cerl.atom_val(:cerl.call_name(node)) in names
  end

  # True when a case subject is exactly the function's parameters in order.
  def same_vars?(arg, params) do
    vars = if :cerl.type(arg) == :values, do: :cerl.values_es(arg), else: [arg]
    length(vars) == length(params) and Enum.all?(Enum.zip(vars, params), fn {a, p} -> same_var?(a, p) end)
  end

  def same_var?(node, var), do: :cerl.type(node) == :var and :cerl.var_name(node) == :cerl.var_name(var)

  # A compiler-generated failure clause can be left to Elixir only when
  # Elixir raises the same reason for the same construct: function_clause for
  # function heads and case_clause for case. Erlang's badmatch and if_clause
  # also lower to case, so those clauses stay and raise their own reason.
  def generated_failure?(clause, tag) do
    body = :cerl.clause_body(clause)

    :compiler_generated in :cerl.get_ann(clause) and primop?(body, :match_fail) and
      failure_tag(hd(:cerl.primop_args(body))) == tag and
      (tag not in [:case_clause, :badmatch] or reports_subject?(clause, hd(:cerl.primop_args(body))))
  end

  # A match such as {ok, V} = X lowers to a case with one unguarded clause
  # and a generated badmatch clause reporting the subject, which is what an
  # Elixir assignment raises. Returns that clause.
  def assignment_case(node) do
    with [clause, failure] <- :cerl.case_clauses(node),
         [_pattern] <- :cerl.clause_pats(clause),
         guard = :cerl.clause_guard(clause),
         true <- :cerl.is_c_atom(guard) and :cerl.atom_val(guard) == true,
         true <- generated_failure?(failure, :badmatch) do
      {:ok, clause}
    else
      _ -> :error
    end
  end

  # Elixir reports the case subject itself, so the generated clause must
  # report exactly the single value its variable pattern matched.
  defp reports_subject?(clause, reason) do
    with [var] <- :cerl.clause_pats(clause),
         :var <- :cerl.type(var),
         :tuple <- :cerl.type(reason),
         [_tag, value] <- :cerl.tuple_es(reason) do
      same_var?(value, var)
    else
      _ -> false
    end
  end

  defp failure_tag(reason) do
    case :cerl.type(reason) do
      :tuple ->
        failure_tag(hd(:cerl.tuple_es(reason)))

      :literal ->
        case :cerl.concrete(reason) do
          tag when is_atom(tag) -> tag
          tuple when is_tuple(tuple) and tuple_size(tuple) > 0 -> elem(tuple, 0)
          _ -> nil
        end

      _ ->
        nil
    end
  end

  # A clause that matches every tuple with this tag and size: the tag
  # literal followed by distinct variables, with no guard.
  def any_record_clause?(clause, tag, size) do
    with [pattern] <- :cerl.clause_pats(clause),
         :tuple <- :cerl.type(pattern),
         [first | rest] <- :cerl.tuple_es(pattern),
         true <- length(rest) + 1 == size,
         true <- :cerl.type(first) == :literal and :cerl.concrete(first) == tag,
         true <- Enum.all?(rest, &(:cerl.type(&1) == :var)),
         true <- length(Enum.uniq_by(rest, &:cerl.var_name/1)) == length(rest),
         guard = :cerl.clause_guard(clause),
         true <- :cerl.is_c_atom(guard) and :cerl.atom_val(guard) == true do
      true
    else
      _ -> false
    end
  end

  # The clauses of a try handler written as a case over its class, reason,
  # and stacktrace variables, without the compiler-generated re-raise. Each
  # remaining clause must match the stacktrace with a variable, and no
  # clause may refer to the handler variables directly.
  def handler_clauses(handler, evars) do
    with :case <- :cerl.type(handler),
         true <- same_vars?(:cerl.case_arg(handler), evars),
         clauses = Enum.reject(:cerl.case_clauses(handler), &reraise?/1),
         true <- Enum.all?(clauses, &(length(:cerl.clause_pats(&1)) == 3 and :cerl.type(List.last(:cerl.clause_pats(&1))) == :var)),
         names = MapSet.new(evars, &:cerl.var_name/1),
         true <- Enum.all?(clauses, fn clause ->
           used = :cerl_trees.free_variables(:cerl.c_seq(:cerl.clause_guard(clause), :cerl.clause_body(clause)))
           MapSet.disjoint?(names, MapSet.new(used))
         end) do
      {:ok, clauses}
    else
      _ -> :error
    end
  end

  defp reraise?(clause) do
    body = :cerl.clause_body(clause)

    with true <- :compiler_generated in :cerl.get_ann(clause),
         true <- primop?(body, :raise),
         [_class, reason, stack] <- :cerl.clause_pats(clause),
         [raised_stack, raised_reason] <- :cerl.primop_args(body) do
      same_var?(raised_stack, stack) and same_var?(raised_reason, reason)
    else
      _ -> false
    end
  end

  # Core Erlang lowers andalso and orelse to a case over the left operand.
  def short_circuit(node) do
    bodies = literal_branches(node)
    literal? = fn body, value -> body && :cerl.type(body) == :literal && :cerl.concrete(body) == value end

    cond do
      literal?.(bodies[true], true) and bodies[false] -> {:orelse, :cerl.case_arg(node), bodies[false]}
      literal?.(bodies[false], false) and bodies[true] -> {:andalso, :cerl.case_arg(node), bodies[true]}
      true -> nil
    end
  end

  defp literal_branches(node) do
    for clause <- :cerl.case_clauses(node),
        [pattern] = :cerl.clause_pats(clause),
        :cerl.type(pattern) == :literal,
        into: %{},
        do: {:cerl.concrete(pattern), :cerl.clause_body(clause)}
  end

  # The compiler lowers receive to a loop over the mailbox primops:
  #
  #   letrec 'recv$^N'/0 = fun () ->
  #       let <Found, Message> = primop 'recv_peek_message'() in
  #       case Found of
  #         <'true'> -> case Message of Clauses end
  #         <'false'> -> let <Expired> = primop 'recv_wait_timeout'(Timeout) in
  #                      case Expired of <'true'> -> After; <'false'> -> loop end
  #       end
  #   in apply 'recv$^N'/0()
  #
  # Matching clauses start with primop 'remove_message'(); the fallback
  # clause calls primop 'recv_next'() and loops. A receive whose only
  # clause matches any message has no case: the 'true' branch removes the
  # message and runs the clause body, as in gen_server's main loop. The
  # result describes the receive expression those primops implement.
  def receive_loop(node) do
    with [{fname, fun}] <- :cerl.letrec_defs(node),
         {name, 0} when is_atom(name) <- :cerl.var_name(fname),
         "recv$" <> _ <- Atom.to_string(name),
         true <- loop_call?(:cerl.letrec_body(node), name) do
      body = :cerl.fun_body(fun)

      case peek_loop(body, name) do
        {:ok, loop} ->
          {:ok, loop}

        # `receive after T -> Action end` has no clauses and only waits.
        :error ->
          case receive_timeout(body, name) do
            {:ok, {_, _} = timeout} -> {:ok, %{name: name, message: nil, clauses: [], timeout: timeout}}
            _ -> :error
          end
      end
    else
      _ -> :error
    end
  end

  defp peek_loop(peek, name) do
    with :let <- :cerl.type(peek),
         [found, message] <- :cerl.let_vars(peek),
         true <- primop?(:cerl.let_arg(peek), :recv_peek_message),
         {:ok, matched, waiting} <- boolean_branches(:cerl.let_body(peek), found),
         {:ok, clauses} <- message_clauses(matched, message),
         {:ok, timeout} <- receive_timeout(waiting, name) do
      {:ok, %{name: name, message: message, clauses: clauses, timeout: timeout}}
    else
      _ -> :error
    end
  end

  defp message_clauses(matched, message) do
    cond do
      :cerl.type(matched) == :case and same_var?(:cerl.case_arg(matched), message) ->
        {:ok, :cerl.case_clauses(matched)}

      :cerl.type(matched) == :seq and primop?(:cerl.seq_arg(matched), :remove_message) ->
        {:ok, [:cerl.c_clause([message], matched)]}

      true ->
        :error
    end
  end

  defp receive_timeout(waiting, name) do
    with :let <- :cerl.type(waiting),
         [expired] <- :cerl.let_vars(waiting),
         wait = :cerl.let_arg(waiting),
         true <- primop?(wait, :recv_wait_timeout),
         [timeout] <- :cerl.primop_args(wait) do
      body = :cerl.let_body(waiting)

      if loop_call?(body, name) do
        {:ok, nil}
      else
        case boolean_branches(body, expired) do
          {:ok, action, again} -> if loop_call?(again, name), do: {:ok, {timeout, action}}, else: :error
          :error -> :error
        end
      end
    else
      _ -> :error
    end
  end

  # Classifies one clause of a receive loop's message case.
  def receive_clause(clause, name) do
    body = :cerl.clause_body(clause)

    cond do
      :cerl.type(body) == :seq and primop?(:cerl.seq_arg(body), :remove_message) ->
        {:match, :cerl.seq_body(body)}

      # A clause whose value goes unused, such as `receive {'DOWN', Ref,
      # ...} -> ok end` before another expression, ends at the removal.
      primop?(body, :remove_message) ->
        {:match, :cerl.c_atom(:ok)}

      :cerl.type(body) == :seq and primop?(:cerl.seq_arg(body), :recv_next) and
          loop_call?(:cerl.seq_body(body), name) ->
        :next

      true ->
        raise ArgumentError, "unsupported receive clause in Core Erlang"
    end
  end

  defp loop_call?(node, name) do
    :cerl.type(node) == :apply and :cerl.apply_args(node) == [] and
      :cerl.type(:cerl.apply_op(node)) == :var and :cerl.var_name(:cerl.apply_op(node)) == {name, 0}
  end

  defp primop?(node, name) do
    :cerl.type(node) == :primop and :cerl.atom_val(:cerl.primop_name(node)) == name
  end

  # A case over a boolean variable with exactly a 'true' and a 'false' clause.
  defp boolean_branches(node, var) do
    with :case <- :cerl.type(node),
         true <- same_var?(:cerl.case_arg(node), var),
         %{true: yes, false: no} = branches when map_size(branches) == 2 <- literal_branches(node),
         2 <- length(:cerl.case_clauses(node)) do
      {:ok, yes, no}
    else
      _ -> :error
    end
  end
end

defmodule ExNative.Frontend.Erlang.Ast do
  @moduledoc false
  # Builders for the expanded Elixir AST that translated definitions use.

  def erlang(name, args), do: remote(:erlang, name, args)
  def remote(module, name, args, meta \\ []), do: {{:., meta, [module, name]}, meta, args}

  # Record tests use the primitive guards that Elixir's is_record/2 uses.
  def record_guard(value, tag, size_test) do
    erlang(:andalso, [
      erlang(:is_tuple, [value]),
      erlang(:andalso, [size_test, erlang(:"=:=", [erlang(:element, [1, value]), tag])])
    ])
  end

  def block([single]), do: single

  def block(items) do
    items =
      Enum.flat_map(items, fn
        {:__block__, _, inner} -> inner
        item -> [item]
      end)

    {:__block__, [], items}
  end

  def tuple([a, b]), do: {a, b}
  def tuple(items), do: {:{}, [], items}

  def values([single]), do: single
  def values(items), do: tuple(items)

  def cons(head, tail) when is_list(tail), do: [head | tail]
  def cons(head, tail), do: [{:|, [], [head, tail]}]

  def capture(call, arity), do: {:&, [], [{:/, [], [call, arity]}]}

  def clause_head(pattern, []), do: pattern
  def clause_head(pattern, [guard]), do: {:when, [], [pattern, guard]}
end
