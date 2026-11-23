ExUnit.start()

defmodule ExNative.Frontend.CaptureTest do
  use ExUnit.Case, async: false

  alias ExNative.Frontend.Capture

  @fixtures __DIR__

  test "compiled definitions preserve lexical expansion, hygiene, and generated wrappers" do
    file = Path.join(@fixtures, "lexical.ex")
    assert {{:ok, %{quoted: quoted, modules: modules}}, []} =
             Capture.compile(File.read!(file), file)

    assert Map.keys(modules) |> Enum.sort() ==
             [M0.Inner, M0.Lexical, M0.Macros, M0.Outer]

    expected = {
      {:outer, 17},
      {{:inner, 17}, {:imported, 17}},
      {:macro, 42},
      17,
      {:generated, 17},
      {:private, 17}
    }

    assert apply(M0.Lexical, :sample, []) == expected
    assert apply(M0.Lexical, :sample, [99]) |> elem(3) == 99

    definitions = modules[M0.Lexical].definitions
    assert {{:sample, 1}, :def, sample_meta, [{_meta, [_arg], [], body}]} =
             List.keyfind(definitions, {:sample, 1}, 0)

    assert sample_meta[:line] == 32
    assert {{:sample, 0}, :def, _, [{_, [], [], {:super, _, [17]}}]} =
             List.keyfind(definitions, {:sample, 0}, 0)

    assert {{:generated, 1}, :def, _, [{_, [_arg], [], {:generated, _value}}]} =
             List.keyfind(definitions, {:generated, 1}, 0)

    assert {{:helper, 1}, :defp, _, _} = List.keyfind(definitions, {:helper, 1}, 0)

    expanded = nodes(body)
    assert remote_call?(expanded, M0.Outer, :transform)
    assert remote_call?(expanded, M0.Inner, :transform)
    assert remote_call?(expanded, M0.Inner, :imported)

    bindings =
      for {:local, meta, context} <- expanded, is_atom(context), into: MapSet.new() do
        {context, Keyword.fetch!(meta, :version)}
      end

    assert [{nil, user_version}, {M0.Macros, macro_version}] =
             Enum.sort_by(bindings, fn {context, _} -> context != nil end)

    assert user_version != macro_version

    assert Enum.any?(nodes(quoted), fn
             {{:., _, [{:__aliases__, _, [:M0, :Macros]}, :hygienic]}, meta, [42]} ->
               meta[:line] == 44 and is_integer(meta[:column]) and
                 is_list(meta[:closing])

             _ ->
               false
           end)
  end

  test "Elixir rejects undefined functions even in an uncalled definition" do
    file = Path.join(@fixtures, "invalid.ex")
    assert {{:error, %CompileError{}}, [diagnostic | _]} =
             Capture.compile(File.read!(file), file)

    assert diagnostic.severity == :error
    assert diagnostic.file == file
    assert diagnostic.message =~ "undefined function missing_function/0"
  end

  defp nodes(ast) do
    {_, terms} = Macro.prewalk(ast, [], fn node, terms -> {node, [node | terms]} end)
    terms
  end

  defp remote_call?(nodes, module, name) do
    Enum.any?(nodes, fn
      {{:., _, [^module, ^name]}, _, [_arg]} -> true
      _ -> false
    end)
  end
end
