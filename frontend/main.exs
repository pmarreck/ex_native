[source, frame | entry] = System.argv()
if File.dir?(source) do
  Code.require_file("project.exs", __DIR__)
else
  Code.require_file("stdlib.exs", __DIR__)
end
ExNative.Frontend.Exchange.write(source, frame, List.first(entry))
