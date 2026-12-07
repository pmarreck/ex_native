# Accepted: a map key may go on through operators looser than `=>`, which
# then marks the outermost; after `x |`, such a key takes `x | a` as its
# left side and the map is no update.
%{k :: ey => "r"}
%{a when b => 1, c <- d => 2}
%{x | a :: b => 1}
%{x | a => 1, b :: c => 2}
