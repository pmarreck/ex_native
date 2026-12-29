{ triple, provider }:
builtins.replaceStrings
  [ "{triple}" "{search}" "{include}" ]
  [ triple ''"native=${provider}/lib"'' ''"${provider}/include"'' ]
  (builtins.readFile ../crates/exnative-cli/src/tls-links.toml.in)
