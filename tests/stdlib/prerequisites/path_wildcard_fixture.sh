#!/usr/bin/env bash
set -u
root=$1
mkdir -p -- "$root/visible/nested" "$root/.hidden_dir" || exit 1
for name in .hidden plain plain.txt abc abcdef 'a-' aA aB aC 'a[' 'a]' '?file' '[file' '{file' \
    caféx 日x 'éx' visible/a.ex visible/a.txt visible/.hidden.ex visible/nested/b.ex .hidden_dir/c.ex; do
    printf '%s\n' "$name" > "$root/$name" || exit 1
done
ln -s -- visible "$root/link" || exit 1
ln -s -- absent "$root/dangling" || exit 1
