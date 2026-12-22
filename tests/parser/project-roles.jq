# Compare every program separately, including repeated native and actor
# builds of the same source. Never collapse repeated alias occurrences.
def position: type == "number" and . > 0 and . == floor;
def occurrence($file):
  .assumed == false and .file == $file and (.line | position) and (.column | position)
  and (.atom | type == "string" and length > 0)
  and ([.assumed, .confirmed_call, .confirmed_struct, .receiver_argument, .config_receiver]
       | all(type == "boolean"))
  and (if .confirmed_call then .role == "call" and (.assumed | not) else true end)
  and (.confirmed_struct == (.role == "struct"))
  and (if .receiver_argument then .role == "value" and (.assumed | not) else true end)
  and (if .config_receiver then (.role == "config" or .role == "value") and (.assumed | not)
       and (.config_path | type == "array" and length >= 2) else true end);

($reference | length == 1) and ($reference[0] | length > 0) and
(reduce inputs as $aliases ($reference[0];
  (input_filename | split("/") | last | rtrimstr(".json")) as $program |
  .[$program] as $expected |
  if $expected == null then error("unexpected program " + $program)
  elif ($aliases | type != "array" or (all(occurrence($expected.file)) | not)) then
    error("invalid source roles for " + $program)
  elif ($aliases | map([.line, .column, .atom, .role]) | sort) != ($expected.sites | sort) then
    error("source role mismatch for " + $program)
  else del(.[$program]) end
) | if length == 0 then true else error("missing programs " + (keys | join(", "))) end)
