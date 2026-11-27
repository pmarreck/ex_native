# shellcheck shell=bash
# Replace fetchMixDeps' metadata-free Git dependency directories with shallow
# repositories that ordinary Mix dependency checks accept.
#
# Usage: stage_git_assets DEPS_DIR WORK_DIR [NAME URL REV SPARSE TREE COMMIT]...
#
# TREE is the locked revision's complete source tree and COMMIT its raw
# upstream commit object. Git must hash COMMIT to REV, and COMMIT must name
# the tree Git computes from TREE, so neither the content nor the metadata
# can be substituted. The working tree is then read from those objects with
# Mix's sparse pattern and must equal the bundled directory.

git_asset_fail() {
    printf 'Git dependency staging failed: %s\n' "$*" >&2
    return 1
}

stage_git_asset() {
    local deps=$1 work=$2 name=$3 url=$4 rev=$5 sparse=$6 tree=$7 commit=$8
    local bundled=$deps/$name staged=$work/git-$name index=$work/git-$name.index
    local git=(git -c safe.directory='*' -c core.autocrlf=false --git-dir="$staged/.git")
    local computed expected hashed

    [[ -d $bundled ]] || git_asset_fail "$name is not in the dependency bundle" || return
    [[ $(<"$bundled/.git/HEAD") == "$rev" ]] ||
        git_asset_fail "$name bundle was not fetched at $rev" || return
    mkdir "$staged" || return
    "${git[@]}" init --quiet || return
    computed=$(GIT_INDEX_FILE=$index "${git[@]}" --work-tree="$tree" add --force --all . &&
        GIT_INDEX_FILE=$index "${git[@]}" write-tree) || return
    expected=$(sed -n '1s/^tree \([0-9a-f]\{40\}\)$/\1/p' "$commit") || return
    [[ -n $expected && $computed == "$expected" ]] ||
        git_asset_fail "$name source tree $computed does not match commit tree $expected" || return
    hashed=$("${git[@]}" hash-object -t commit -w --stdin < "$commit") || return
    [[ $hashed == "$rev" ]] || git_asset_fail "$name commit object hashes to $hashed, not $rev" || return
    printf '%s\n' "$rev" > "$staged/.git/shallow" || return
    printf '%s\n' "$rev" > "$staged/.git/HEAD" || return
    "${git[@]}" fsck --no-progress --connectivity-only HEAD > "$work/git-$name.fsck" 2>&1 ||
        git_asset_fail "$name objects are incomplete" || return
    "${git[@]}" config remote.origin.url "$url" || return
    "${git[@]}" config core.sparsecheckout true || return
    mkdir -p "$staged/.git/info" || return
    printf '%s' "$sparse" > "$staged/.git/info/sparse-checkout" || return
    (cd "$staged" && "${git[@]}" --work-tree=. read-tree -mu HEAD) || return
    diff -r --exclude=.git "$bundled" "$staged" > "$work/git-$name.diff" ||
        git_asset_fail "$name checkout differs from the pinned dependency bundle" || return
    mv "$bundled" "$work/bundled-$name" && mv "$staged" "$bundled"
}

stage_git_assets() {
    local deps=$1 work=$2
    shift 2
    while (($# >= 6)); do
        stage_git_asset "$deps" "$work" "$1" "$2" "$3" "$4" "$5" "$6" || return
        shift 6
    done
    (($# == 0)) || git_asset_fail 'incomplete Git dependency arguments'
}
