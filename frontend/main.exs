[source, frame | entry] = System.argv()
Code.require_file("project.exs", __DIR__)
ExNative.Frontend.Exchange.write(source, frame, List.first(entry))
