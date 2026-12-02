[source, upstream] = System.argv()
Code.require_file(source)
ExUnit.start(seed: 0)

{:__block__, meta,
 [{{:., _, [{:__aliases__, _, [:Code]}, :require_file]}, _, ["test_helper.exs", _]}, suite]} =
  upstream |> File.read!() |> Code.string_to_quoted!(file: upstream)
suite =
  Macro.prewalk(suite, fn
    # The native fixture supplies the API comparison, including the examples.
    {:doctest, _, [{:__aliases__, _, [:Base]}]} -> :ok
    {:__aliases__, alias_meta, [:Base]} -> {:__aliases__, alias_meta, [:ExNative, :Std, :Base]}
    expression -> expression
  end)
Code.compile_quoted({:__block__, meta, [suite]}, upstream)
