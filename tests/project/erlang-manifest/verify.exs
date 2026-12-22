[manifest] = System.argv()

expected =
  manifest
  |> File.stream!()
  |> Stream.map(&String.trim/1)
  |> Stream.reject(&(&1 == "" or String.starts_with?(&1, "#")))
  |> Enum.sort()

ast = File.read!("lib/native_manifest.ex") |> Code.string_to_quoted!()
{_, called} = Macro.prewalk(ast, [], fn
  {{:., _, [{:__aliases__, _, [:IO]}, :inspect]}, _, [
    {{:., _, [module, name]}, _, args} | options
  ]} = node, entries when is_atom(module) and options in [
    [],
    [[custom_options: [sort_maps: true]]],
    [[width: :infinity, custom_options: [sort_maps: true]]]
  ] ->
    {node, ["#{module}__#{name}__#{length(args)}" | entries]}

  # A dotted unquote in a definition expands during compilation. Match
  # the same explicit apply and arity as the generated OTP corpus.
  {{:., _, [{:__aliases__, _, [:IO]}, :inspect]}, _, [
    {:apply, _, [:uri_string, :unquote, [_]]}
  ]} = node, entries ->
    {node, ["uri_string__unquote__1" | entries]}

  node, entries ->
    {node, entries}
end)

if Enum.sort(called) != expected do
  raise "manifest calls differ: missing #{inspect(expected -- called)}, extra #{inspect(called -- expected)}"
else
  NativeManifest.main()
end
