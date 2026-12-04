defmodule NativeUpstreamExtract do
  def generate(test_root, output) do
    File.mkdir_p!(output)
    verify_binary_literal_rendering!()
    ExUnit.start(autorun: false, seed: 0)

    for {file, module, cases} <- selection() do
      path = Path.join(test_root, file <> "_test.exs")
      output_name = Path.basename(file)
      source = File.read!(path)
      {:__block__, _, [_helper | originals]} = Code.string_to_quoted!(source, file: path)

      # These suites need no fixtures from their repository test helper.
      suites =
        originals
        |> reference_modules(file)
        |> qualify_reference(file, cases)
        |> Enum.map(fn {:defmodule, _, [name, [do: {:__block__, _, forms}]]} = original ->
          Code.compile_quoted(original, path)
          {:__aliases__, _, parts} = name
          {List.last(parts), forms}
        end)

      all_tests =
        for {suite, forms} <- suites, {:test, _, [name, [do: body]]} <- forms do
          {suite, name, body}
        end

      described_tests =
        for {suite, forms} <- suites,
            {:describe, _, [group, [do: block]]} <- forms,
            {:test, _, [name, [do: body]]} <- block_forms(block) do
          {{:describe, group, name}, {suite, group <> " " <> name, body}}
        end

      # Every doctest the selected suites declare.
      doctests =
        for {suite, forms} <- suites, {:doctest, _, [{:__aliases__, _, parts}]} <- forms,
            {name, body} <- doctests(Module.concat(parts)) do
          {suite, name, body}
        end

      selected =
        if cases == :all do
          all_tests
        else
          Enum.flat_map(cases, fn
            :doctests -> doctests
            {:doctests, except: held} -> held_back(doctests, held)
            {:describe, _, _} = key -> [described_test!(described_tests, key, file)]
            {suite, name} -> [Enum.find(all_tests, &(elem(&1, 0) == suite and elem(&1, 1) == name))]
            name -> [List.keyfind(all_tests, name, 1)]
          end)
        end

      tests = Enum.map(selected, fn {_, name, body} -> {name, body} end)
      forms = Enum.flat_map(suites, &elem(&1, 1))

      declarations =
        forms
        |> Enum.filter(fn {form, _, _} -> form in [:import, :require, :def, :defp] end)
        |> native_declarations(file)

      functions =
        Enum.with_index(tests, fn {name, body}, index ->
          body = native_test_body(body, file, name)
          function = String.to_atom("upstream_case_#{index}")

          definition =
            quote do
              defp unquote(function)() do
                unquote(body)
              end
            end

          call =
            quote do
              IO.puts(unquote(name))
              unquote(function)()
            end

          {definition, call}
        end)

      {definitions, calls} = Enum.unzip(functions)
      {support_modules, support_aliases} = native_support(suites, file)

      program =
        quote do
          unquote_splicing(support_modules)

          defmodule NativeUpstreamAssertions do
            # A match passes when it matches and binds its variables, whatever
            # the value, as ExUnit's assert/1 treats one.
            defmacro assert({:=, _, [_pattern, _value]} = match), do: match

            defmacro assert(value) do
              quote do
                if unquote(value), do: :ok, else: raise("pinned assertion failed")
              end
            end

            defmacro refute(value) do
              quote do
                assert(!unquote(value))
              end
            end

            defmacro flunk(message) do
              quote do
                raise(unquote(message))
              end
            end

            # Returns the exception, as ExUnit's assert_raise/2 does.
            defmacro assert_raise(type, assertion) do
              quote do
                result =
                  try do
                    unquote(assertion).()
                    nil
                  rescue
                    error in [unquote(type)] -> error
                  end

                assert(result != nil)
                result
              end
            end

            # A doctest's expected message that ends in ... matches any
            # message with that prefix, as ExUnit.DocTest compares them.
            defmacro assert_doctest_raise(type, message, assertion) do
              match_message =
                if String.ends_with?(message, "...") do
                  prefix = binary_part(message, 0, byte_size(message) - 3)

                  quote do
                    actual = Exception.message(error)

                    byte_size(actual) >= unquote(byte_size(prefix)) and
                      binary_part(actual, 0, unquote(byte_size(prefix))) == unquote(prefix)
                  end
                else
                  quote(do: Exception.message(error) == unquote(message))
                end

              quote do
                result =
                  try do
                    unquote(assertion).()
                    false
                  rescue
                    error in [unquote(type)] -> unquote(match_message)
                  end

                assert(result)
              end
            end

            defmacro assert_raise(type, message, assertion) do
              quote do
                expected_message = unquote(message)

                result =
                  try do
                    unquote(assertion).()
                    false
                  rescue
                    error in [unquote(type)] ->
                      actual_message = Exception.message(error)

                      case is_binary(expected_message) do
                        true -> actual_message == expected_message
                        false -> actual_message =~ expected_message
                      end
                  end

                assert(result)
              end
            end
          end

          defmodule unquote(module) do
            import NativeUpstreamAssertions
            unquote_splicing(support_aliases)
            unquote_splicing(declarations)
            unquote_splicing(definitions)

            def main do
              unquote_splicing(calls)
            end
          end
        end

      program = independent_map_fixture(program, file, forms)
      header = source |> String.split("\n\n", parts: 2) |> hd()
      generated = header <> "\n\n" <> render_fixture(program) <> "\n"
      file_path = Path.join(output, output_name <> ".ex")
      Code.string_to_quoted!(generated, file: file_path)
      File.write!(file_path, generated)

      File.write!(
        Path.join(output, output_name <> ".cases"),
        Enum.map_join(tests, "", fn {name, _} -> name <> "\n" end)
      )
    end

    %{failures: 0} = ExUnit.run()
  end

  defp block_forms({:__block__, _, forms}), do: forms
  defp block_forms(form), do: [form]

  defp described_test!(tests, key, file) do
    case for({^key, test} <- tests, do: test) do
      [test] -> test
      _ -> raise ArgumentError, "expected one test matching #{inspect(key)} in #{file}"
    end
  end

  defp render_fixture(program) do
    # On the pinned Elixir, the printer inspects U+FFFE and U+FFFF in
    # ordinary binary literals as hex escapes the parser does not accept.
    # Use byte literals for those strings. Sigil payloads are source text
    # and the printer already renders their binary fragments correctly.
    {program, []} =
      Macro.traverse(
        program,
        [],
        fn node, path -> {node, [literal_context(node) | path]} end,
        fn
          binary, [_current, :bitstring, :sigil | path] when is_binary(binary) ->
            {binary, [:bitstring, :sigil | path]}

          binary, [_current | path] when is_binary(binary) ->
            literal =
              if String.contains?(binary, [<<0xFFFE::utf8>>, <<0xFFFF::utf8>>]) do
                {:<<>>, [], :binary.bin_to_list(binary)}
              else
                binary
              end

            {literal, path}

          node, [_current | path] ->
            {node, path}
        end
      )

    Macro.to_string(program)
  end

  defp literal_context({:<<>>, _, _}), do: :bitstring

  defp literal_context({name, _, [{:<<>>, _, _}, modifiers]})
       when is_atom(name) and is_list(modifiers) do
    if String.starts_with?(Atom.to_string(name), "sigil_"), do: :sigil, else: :expression
  end

  defp literal_context(_), do: :expression

  defp verify_binary_literal_rendering! do
    expressions = [
      ~S["abc\u{FFFE}\u{FFFF}def"],
      ~S["abc\\x{FFFF}def"],
      "~S(abc" <> <<0xFFFF::utf8>> <> "def)",
      ~S["a#{"x\u{FFFF}"}b"],
      ~S[<<"abc\u{FFFF}def">>],
      ~S[case "abc\u{FFFF}" do "abc\u{FFFF}" -> :matches end]
    ]

    Enum.each(expressions, fn expression ->
      quoted = Code.string_to_quoted!(expression)
      {expected, _} = Code.eval_quoted(quoted)
      {^expected, _} = Code.eval_string(render_fixture(quoted))
    end)
  end

  # Every held-back name must still name a doctest, so the list cannot go stale.
  defp held_back(doctests, held) do
    names = Enum.map(doctests, &elem(&1, 1))
    [] = held -- names
    Enum.reject(doctests, &(elem(&1, 1) in held))
  end

  # A doctest's generated body calls ExUnit.DocTest to compare results. The
  # fixture makes the same comparisons with its own assertions, so no ExUnit
  # code is compiled natively.
  defp doctests(module) do
    for {name, body, _meta} <- ExUnit.DocTest.__doctests__(module, []) do
      {name, Macro.prewalk(body, &doctest_check/1)}
    end
  end

  defp doctest_check({{:., _, [module, check]}, _, args} = node) do
    if module in [ExUnit.DocTest, {:__aliases__, [alias: false], [:ExUnit, :DocTest]}] or
         match?({:__aliases__, _, [:ExUnit, :DocTest]}, module),
       do: doctest_assertion(check, args),
       else: node
  end

  defp doctest_check(node), do: node

  # __test__/8 compares with a pinned match, which is strict equality, and
  # __assert__/1 checks an iex> line that is a match, as assert/1 does.
  defp doctest_assertion(:__test__, [value, expected | _]),
    do: quote(do: assert(unquote(value) === unquote(expected)))

  defp doctest_assertion(:__assert__, [match]), do: quote(do: assert(unquote(match)))

  defp doctest_assertion(:__error__, [fun, message, type | _]),
    do: quote(do: assert_doctest_raise(unquote(type), unquote(message), unquote(fun)))

  defp doctest_assertion(check, _args),
    do: raise(ArgumentError, "unsupported doctest check ExUnit.DocTest.#{check}")

  defp selection do
    {selection, _binding} = Code.eval_file(Path.join(__DIR__, "selection.exs"))
    selection
  end

  # The selected WithTest and MapTest helpers read their process dictionary defaults.
  # The native fixtures preserve the original assertions.
  defp native_declarations(forms, file) when file in ["kernel/with", "map"], do: substitute_process_defaults(forms)
  defp native_declarations(forms, "kernel/comprehension"), do: Enum.reject(forms, &match?({:import, _, _}, &1))
  defp native_declarations(forms, _file), do: forms

  defp native_test_body(body, "kernel", name) when name in ["and/2", "or/2", "hd/1", "tl/1", "is_map_key/2"],
    do: substitute_process_defaults(body)

  defp native_test_body(body, _file, _name), do: body

  defp native_support(suites, "inspect") do
    {:MapTest, forms} = List.keyfind(suites, :MapTest, 0)

    [public_struct] =
      for {:defmodule, meta, [{:__aliases__, name_meta, [:Public]}, module_body]} <- forms do
        {:defmodule, meta, [{:__aliases__, name_meta, [:Inspect, :MapTest, :Public]}, module_body]}
      end

    {[public_struct], [quote(do: alias Inspect.MapTest.Public)]}
  end

  defp native_support([{_, forms}], "map") do
    [sample] = for {:@, _, [{:sample, _, [_]}]} = attribute <- forms, do: attribute
    [record] =
      for {:defmodule, meta, [{:__aliases__, name_meta, [:ExternalUser]}, body]} <- forms do
        {:defmodule, meta, [{:__aliases__, name_meta, [:MapTest, :ExternalUser]}, body]}
      end

    {[record], [sample, quote(do: alias MapTest.ExternalUser)]}
  end

  defp native_support(_suites, _file), do: {[], []}

  # The generated assertions and the held Map examples use the same inputs
  # and conditions without pulling stock macro implementations into the
  # collection provenance report.
  defp independent_map_fixture(program, "map", forms) do
    [sample] = for {:@, _, [{:sample, _, [value]}]} <- forms, do: value

    Macro.prewalk(program, fn
      {:@, _, [{:sample, _, [_]}]} ->
        nil

      {:@, _, [{:sample, _, context}]} when is_atom(context) ->
        sample

      {:if, _, [condition, clauses]} when is_list(clauses) ->
        yes = Keyword.fetch!(clauses, :do)
        no = Keyword.get(clauses, :else)
        quote do
          case unquote(condition) do
            value when :erlang.orelse(value === false, value === nil) -> unquote(no)
            _ -> unquote(yes)
          end
        end

      {:raise, _, [message]} ->
        quote do: :erlang.error(RuntimeError.exception(unquote(message)))

      {:and, _, [left, right]} ->
        quote do: :erlang.andalso(unquote(left), unquote(right))

      {:in, _, [item, choices]} = original when is_list(choices) ->
        if Enum.all?(choices, &is_atom/1), do: atom_membership(item, choices), else: original

      original ->
        original
    end)
  end

  defp independent_map_fixture(program, _file, _forms), do: program

  defp atom_membership(item, choices) do
    binding = Macro.unique_var(:map_test_item, __MODULE__)
    test = Enum.reduce(choices, false, fn choice, next ->
      quote do: :erlang.orelse(unquote(binding) === unquote(choice), unquote(next))
    end)

    quote do
      case unquote(item) do
        unquote(binding) -> unquote(test)
      end
    end
  end

  defp substitute_process_defaults(ast) do
    Macro.prewalk(ast, fn
      {{:., _, [{:__aliases__, _, [:Process]}, :get]}, _, [:unused, default]} -> default
      node -> node
    end)
  end

  # KernelTest has fixtures that write BEAM files and start external commands.
  # Register only the selected tests and their local helpers with real ExUnit.
  defp qualify_reference(modules, "kernel", cases) do
    for {:defmodule, meta, [name, [do: {:__block__, block, forms}]]} <- modules do
      declarations =
        Enum.filter(forms, fn
          {:use, _, [{:__aliases__, _, [:ExUnit, :Case]} | _]} -> true
          {:def, _, [{:id, _, _} | _]} -> true
          _ -> false
        end)

      tests =
        forms
        |> Enum.flat_map(fn
          {:describe, _, [group, [do: {:__block__, _, tests}]]} ->
            for {:test, meta, [name, body]} <- tests, do: {:test, meta, [group <> " " <> name, body]}

          {:test, _, _} = test -> [test]
          _ -> []
        end)
        |> Enum.filter(fn {:test, _, [name, _]} -> name in cases end)

      {:defmodule, meta, [name, [do: {:__block__, block, declarations ++ tests}]]}
    end
  end

  defp qualify_reference(modules, "inspect", cases) do
    Enum.map(modules, fn
      {:defmodule, meta, [{:__aliases__, _, [:Inspect, :OthersTest]} = name,
                        [do: {:__block__, block, forms}]]} ->
        forms = Enum.filter(forms, fn
          {:use, _, [{:__aliases__, _, [:ExUnit, :Case]} | _]} -> true
          {:@, _, [{:tag, _, [:re_import]}]} -> true
          {:test, _, [name, _]} -> {:OthersTest, name} in cases
          _ -> false
        end)
        {:defmodule, meta, [name, [do: {:__block__, block, forms}]]}

      module ->
        module
    end)
  end

  defp qualify_reference(modules, _file, _cases), do: modules

  defp reference_modules(modules, "inspect") do
    Enum.filter(modules, fn
      {:defmodule, _, [{:__aliases__, _, [:Inspect, suite]}, _]} ->
        suite in [:AtomTest, :NumberTest, :BitStringTest, :TupleTest, :ListTest, :MapTest, :OthersTest]

      _ ->
        false
    end)
  end

  defp reference_modules(modules, _file), do: modules
end

[test_root, output] = System.argv()
NativeUpstreamExtract.generate(test_root, output)
