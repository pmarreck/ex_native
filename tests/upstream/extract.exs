defmodule NativeUpstreamExtract do
  def generate(test_root, output) do
    File.mkdir_p!(output)
    ExUnit.start(autorun: false, seed: 0)

    for {file, module, cases} <- [
          {"bitwise", NativeUpstreamBitwise, :all},
          {"range", NativeUpstreamRange, ["fields", "inspect"]},
          {"map", NativeUpstreamMap,
           ["maps in attributes", "maps keywords and atoms", "maps with variables",
            "map_size/1", "update maps", "map dot access", "variable keys", "structs"]},
          {"kernel", NativeUpstreamKernel,
           [
             "op ambiguity",
             "^",
             "match?/2",
             "binding/0 and binding/1",
             "then/2",
             "and/2",
             "or/2",
             "tl/1",
             "hd/1",
             "is_map_key/2",
             "=/2 can be reassigned",
             "=/2 can be reassigned inside a list",
             "=/2 can be reassigned inside a keyword list",
             "=/2 can be reassigned inside a call",
             "=/2 can be reassigned inside a multi-argument call",
             "=/2 ++/2 works in matches"
           ]},
          {"integer", NativeUpstreamInteger,
           [
             "is_odd/1",
             "is_even/1",
             "mod/2",
             "mod/2 raises ArithmeticError when divisor is 0",
             "floor_div/2",
             "floor_div/2 raises ArithmeticError when divisor is 0",
             "floor_div/2 raises ArithmeticError when non-integers used as arguments",
             "ceil_div/2",
             "ceil_div/2 raises ArithmeticError when divisor is 0",
             "ceil_div/2 raises ArithmeticError when non-integers used as arguments",
             "parse/2",
             "to_string/2"
           ]},
          {"regex", NativeUpstreamRegex,
           [
             "multiline",
             "precedence",
             "backreference",
             "export",
             "source",
             "literal source",
             "Unicode",
             "compile/1",
             "compile/1 with Erlang options",
             "compile!/1",
             "opts/1",
             "names/1",
             "match?/2",
             "named_captures/2",
             "run/2",
             "run/3 with :all_names as the value of the :capture option",
             "run/3 with :index as the value of the :return option",
             "run/3 with :offset",
             "scan/2",
             "scan/2 with :all_names as the value of the :capture option",
             "scan/2 with :offset",
             "split/2,3",
             "split/3 with the :on option",
             "split/3 with the :include_captures option",
             "replace/3,4",
             "escape"
           ]},
          {"list", NativeUpstreamList,
           [
             "cons cell precedence",
             "wrap/1",
             "improper?/1",
             "flatten/1",
             "flatten/2",
             "duplicate/2",
             "first/1",
             "first/2",
             "first!/1",
             "last/1",
             "last/2",
             "last!/1"
           ]},
          {"string", NativeUpstreamString,
           [
             "split_at/2",
             "split_at/2 with malformed",
             "graphemes/1",
             "next_grapheme/1",
             "first/1",
             "last/1",
             "length/1",
             "at/2",
             "slice/3",
             "reverse/1",
             "codepoints/1",
             "next_codepoint/1",
             "duplicate/2",
             "trim/1,2",
             "trim_leading/1,2",
             "trim_trailing/1,2",
             "myers_difference/2",
             "starts_with?/2",
             "ends_with?/2",
             "contains?/2",
             "upcase/1",
             "upcase/1 with UTF-8",
             "upcase/1 with UTF-8 multibyte",
             "upcase/1 with ascii",
             "upcase/1 with turkic",
             "downcase/1",
             "downcase/1 with UTF-8",
             "downcase/1 with greek final sigma",
             "downcase/1 with ascii",
             "downcase/1 with turkic"
           ]},
          {"kernel/sigils", NativeUpstreamSigils,
           [
             "sigil s",
             "sigil s with heredoc",
             "sigil S",
             "sigil S newline",
             "sigil S with heredoc",
             "sigil c",
             "sigil C",
             "sigils matching"
           ]},
          {"kernel/with", NativeUpstreamWith,
           [
             "basic with",
             "matching with",
             "with guards",
             "pin matching with",
             "pin matching with multiple else",
             "two levels with",
             "binding inside with",
             "does not leak variables to else",
             "with shadowing",
             "with extra guards",
             "else conditions",
             "else conditions with match error"
           ]},
          {"kernel/comprehension", NativeUpstreamComprehension,
           [
             "for comprehensions",
             "for comprehensions with matching",
             "for comprehensions with pin matching",
             "for comprehensions with guards",
             "for comprehensions with guards and filters",
             "for comprehensions with map key matching",
             "for comprehensions with filters",
             "nested for comprehensions with unique values",
             "for comprehensions with nilly filters",
             "for comprehensions with errors on filters",
             "for comprehensions with variables in filters",
             "for comprehensions with two enum generators",
             "for comprehensions with two enum generators and filters",
             "for comprehensions generators precedence",
             "for comprehensions with shadowing",
             "for comprehensions with binary, enum generators and filters",
             "for comprehensions into list",
             "for comprehensions into binary",
             "for comprehensions into dynamic binary",
             "for comprehensions of map into map",
             "for comprehensions with reduce, generators and filters",
             "for comprehensions with matched reduce",
             "list for comprehensions",
             "list for comprehensions with matching",
             "list for comprehensions with filters",
             "list for comprehensions with nilly filters",
             "list for comprehensions with variables in filters",
             "list for comprehensions into list",
             "list for comprehensions into binary",
             "list for comprehensions into dynamic binary",
             "list for comprehensions with reduce, generators and filters",
             "binary for comprehensions",
             "binary for comprehensions with inner binary",
             "binary for comprehensions with two generators",
             "binary for comprehensions into list",
             "binary for comprehensions into binary",
             "binary for comprehensions into dynamic binary",
             "binary for comprehensions with literal matches",
             "binary for comprehensions with variable size",
             "binary for comprehensions with chunk matching",
             "binary for comprehensions with reduce, generators and filters"
           ]},
          {"inspect", NativeUpstreamInspect,
           [
             "basic",
             "empty",
             "true, false, nil",
             "with uppercase letters",
             "aliases",
             "with integers",
             "with trailing ? or !",
             "operators",
             "::",
             "with @",
             "others",
             "escaping",
             "integer",
             "float",
             {:NumberTest, "decimal"},
             {:NumberTest, "hex"},
             {:NumberTest, "octal"},
             {:NumberTest, "binary"},
             {:BitStringTest, "binary"},
             {:BitStringTest, "infer"},
             {:BitStringTest, "as strings"},
             {:BitStringTest, "as binaries"},
             {:BitStringTest, "escaping"},
             {:BitStringTest, "UTF-8"},
             {:BitStringTest, "unprintable with limit"},
             {:BitStringTest, "printable limit"},
             {:TupleTest, "empty"},
             {:TupleTest, "basic"},
             {:TupleTest, "with limit"},
             {:ListTest, "printable"},
             {:ListTest, "opt infer"},
             {:ListTest, "opt as charlists"},
             {:ListTest, "opt as lists"},
             {:ListTest, "basic"},
             {:ListTest, "keyword"},
             {:ListTest, "improper"},
             {:ListTest, "printable limit"},
             {:ListTest, "with limit"},
             {:ListTest, "keyword operators"},
             {:ListTest, "non printable"},
             {:ListTest, "codepoints"},
             {:ListTest, "empty"},
             {:MapTest, "keyword"},
             {:MapTest, "with limit"},
             {:MapTest, "basic"},
             {:MapTest, "public struct"},
             {:MapTest, "colors"},
             {:AtomTest, "colors"},
             {:NumberTest, "integer colors"},
             {:NumberTest, "float colors"},
             {:TupleTest, "colors"},
             {:ListTest, "colors"},
             {:ListTest, "keyword with colors"},
             {:ListTest, "limit with colors"},
             {:OthersTest, "regex"},
             {:OthersTest, "exported regex"},
             {:OthersTest, "external Erlang funs"}
           ]}
        ] do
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

      selected =
        if cases == :all do
          all_tests
        else
          Enum.map(cases, fn
            {suite, name} -> Enum.find(all_tests, &(elem(&1, 0) == suite and elem(&1, 1) == name))
            name -> List.keyfind(all_tests, name, 1)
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

            defmacro assert_raise(type, assertion) do
              quote do
                result =
                  try do
                    unquote(assertion).()
                    false
                  rescue
                    _error in [unquote(type)] -> true
                  end

                assert(result)
              end
            end

            defmacro assert_raise(type, message, assertion) do
              match_message =
                case message do
                  {:sigil_r, _, _} -> quote(do: Exception.message(error) =~ unquote(message))
                  _ -> quote(do: Exception.message(error) == unquote(message))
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

      header = source |> String.split("\n\n", parts: 2) |> hd()
      File.write!(
        Path.join(output, output_name <> ".ex"),
        header <> "\n\n" <> Macro.to_string(program) <> "\n"
      )

      File.write!(
        Path.join(output, output_name <> ".cases"),
        Enum.map_join(tests, "", fn {name, _} -> name <> "\n" end)
      )
    end

    %{failures: 0} = ExUnit.run()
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
