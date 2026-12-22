# Evaluated inside the native and actor loop in independent-positions.sh.
rejected Copies.mixed_chain Missing.Bad late
selected Copies.saved_chain '[]' '[[11,15],[24,16]]'
rejected Copies.recursive_forward unknown late
rejected Copies.build_bad Missing.Bad late
selected Copies.build_ok '[]' '[[11,15],[53,11]]'
selected Copies.self_ref '[]' '[[11,15]]'
rejected Copies.self_bad Missing.Bad late
rejected Copies.circular_copy Missing.Bad late
selected Copies.circular_good '[]' '[[11,15]]'
selected Copies.from_call '[]' '[[11,15],[92,11]]'
rejected Copies.from_call_bad Missing.Bad late
selected Copies.argument_second '[]' '[[11,15],[104,14]]'
rejected Copies.argument_first Missing.Other late
rejected Copies.transformed_builder unknown late
rejected Copies.current_after_copy Missing.Bad late
selected Copies.old_after_copy '[]' '[[11,15]]'
rejected Copies.absent_second unknown late
rejected Copies.branch_head unknown late
rejected Copies.recursive_unknown unknown late
rejected Copies.recursive_change unknown late
rejected Copies.copy_after_drop unknown late
rejected Copies.copy_after_reverse unknown late
rejected Copies.copy_branch_literal unknown late
rejected Copies.copy_branch_local unknown late
rejected Copies.outer_bad Missing.Bad late
selected Copies.outer_ok '[]' '[[11,15],[197,11]]'
rejected Copies.build_copy_bad Missing.Bad late
selected Copies.build_copy_ok '[]' '[[11,15]]'
rejected Copies.last_after_copy unknown late
rejected Copies.last_list unknown late
rejected Copies.last_match Missing.Bad late

# The first element of the source setting survives a singleton copy.
# Changed settings, transformed lists and later positions need their own proof.
selected Copies.other '[[2,25]]' '[[11,15]]'
rejected Copies.other_bad Missing.Raw reverse
selected Copies.other_get '[[2,25]]' '[[11,15]]'
selected Copies.other_argument '[[2,25]]' '[[11,15]]'
rejected Copies.other_argument_bad Missing.Raw reverse
rejected Copies.other_changed unknown late
rejected Copies.other_mutable unknown late
rejected Copies.other_reverse Missing.Raw mods
rejected Copies.other_second unknown late
rejected Copies.other_then_bad Missing.Bad late
selected Copies.other_saved '[[2,25]]' '[[11,15]]'
selected Copies.other_repeated '[[2,25]]' '[[11,15]]'

# Row selection survives a local variable, a pattern or a list endpoint.
# Another position in the same list may name an unavailable module.
selected Copies.bound_value '[[2,25]]' '[[11,15]]'
rejected Copies.bound_bad Missing.Raw reverse
selected Copies.first_item '[[2,25]]' '[[11,15]]'
rejected Copies.first_bad Missing.Raw reverse
selected Copies.match_item '[[2,25]]' '[[11,15]]'
rejected Copies.match_bad Missing.Raw reverse
selected Copies.second_match '[[3,41]]' '[[11,15]]'
rejected Copies.second_match_bad Missing.Raw mods
selected Copies.last_item '[[3,41]]' '[[11,15]]'
rejected Copies.last_bad Missing.Raw mods
selected Copies.fallback '[[2,25]]' '[[11,15]]'
rejected Copies.out_of_range Missing.Bad late
rejected Copies.branch_list Missing.Bad late
rejected Copies.branch_head_value Missing.Bad late
rejected Copies.mutable_first unknown late
rejected Copies.copied_reverse Missing.Raw mods
rejected Copies.runtime_choice unknown late

# The receiver comes from the setting at the original read. Later
# overwrites must still affect any fresh read, even in the same helper.
selected Saves.saved_source '[[2,25]]' '[[11,15]]'
rejected Saves.saved_bad Missing.Raw reverse
selected Saves.through_list '[[2,25]]' '[[11,15]]'
selected Saves.through_nested '[[2,25]]' '[[11,15]]'
selected Saves.across_drop '[[2,25]]' '[[11,15]]'
rejected Saves.saved_then_live Missing.Bad mods
selected Saves.live_then_saved '[[2,25]]' '[[11,15],[67,11]]'
rejected Saves.overwritten_first unknown late
rejected Saves.maybe_before unknown late
selected Saves.maybe_after '[[2,25]]' '[[11,15]]'
rejected Saves.repeated_read unknown late
rejected Saves.after_transform unknown late
rejected Saves.swapped_call unknown late
selected Saves.saved_call '[[2,25]]' '[[11,15]]'

# Deletion supplies no replacement rows. A getter or List.first can
# still return a missing module through its fallback.
rejected Saves.delete_default unknown late
rejected Saves.optional_default unknown late
rejected Saves.missing_default unknown late
rejected Saves.default_side_effect unknown late
rejected Saves.cell_choice Missing.Raw reverse
rejected Saves.pattern_arm Missing.Raw reverse
rejected Saves.nested_alias unknown late
rejected Saves.twice unknown late
rejected Saves.shared unknown late
selected Saves.boot_saved '[[2,25]]' '[[11,15]]'
selected Saves.closure_head '[]'

# A view can be empty on every branch. The fallback then supplies
# the receiver. Its effects still run, and a longer list can win.
selected Saves.first_empty '[]' '[[11,15],[219,40]]'
selected Saves.last_empty '[]' '[[11,15],[225,45]]'
rejected Saves.first_missing Missing.Bad late
rejected Saves.last_missing Missing.Bad late
rejected Saves.first_dynamic unknown late
rejected Saves.first_some Missing.Raw mods
rejected Saves.last_some Missing.Raw reverse
rejected Saves.overwrite_empty unknown late
rejected Saves.empty_config Missing.Default alternate
rejected Saves.empty_effect Missing.Bad late

# A known end survives a runtime-sized operand. A cut that can
# remove this end must still account for the unbounded middle.
selected Saves.joined_last '[]' '[[280,42]]'
selected Saves.joined_reverse '[]' '[[284,39]]'
selected Saves.joined_one '[]' '[[288,20]]'
selected Saves.joined_left '[]' '[[292,28]]'
rejected Saves.joined_bad Missing.Bad late
rejected Saves.joined_dynamic unknown late
rejected Saves.joined_middle unknown late
selected Saves.joined_default '[]' '[[308,29]]'
selected Saves.joined_saved '[]' '[[312,29]]'
rejected Saves.joined_overwritten unknown late
selected Saves.joined_reverse_cons '[]' '[[323,15]]'
rejected Saves.joined_cut unknown late
selected Saves.joined_kept '[]' '[[331,29]]'

# The helper can supply an end itself or receive it from another caller.
# Local binding numbers are meaningful only inside the defining function.
selected Saves.helper_last '[]' '[[335,35]]'
selected Saves.helper_head '[]' '[[336,28]]'
selected Saves.helper_bound '[]' '[[338,31]]'
selected Saves.helper_call '[]' '[[341,34]]'
selected Saves.helper_relay '[]' '[[341,34]]'
selected Saves.helper_alias '[]' '[[371,37]]'
selected Saves.helper_swap '[]' '[[375,39]]'
rejected Saves.helper_absent Missing.Absent late
rejected Saves.helper_unknown unknown late
selected Saves.helper_nested '[]' '[[387,50]]'

# A fixed-width fragment shifts the next slot even when its own value
# is computed. A runtime list or a cut can instead hide a known slot.
selected Saves.fragments_left '[]' '[[396,34]]'
selected Saves.fragments_right '[]' '[[400,30]]'
selected Saves.fragments_concat '[]' '[[404,51]]'
selected Saves.fragments_empty '[]' '[[408,30]]'
selected Saves.fragments_swapped '[]' '[[412,50]]'
selected Saves.fragments_after '[]' '[[392,39]]'
selected Saves.fragments_before '[]' '[[393,43]]'
selected Saves.fragments_many '[]' '[[427,8]]'
rejected Saves.fragments_bad_head Missing.Bad late
rejected Saves.fragments_bad_tail Missing.Bad late
rejected Saves.fragments_dynamic_head unknown late
rejected Saves.fragments_dynamic_tail unknown late
rejected Saves.fragments_unbounded unknown late
rejected Saves.fragments_cut unknown late
