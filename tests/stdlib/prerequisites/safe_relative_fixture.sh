#!/usr/bin/env bash
set -u
base=$1
mkdir -p -- "$base/nested/dir" || exit 1
printf 'ordinary\n' > "$base/ordinary" || exit 1
ln -s -- nested/dir "$base/inside" || exit 1
ln -s -- missing "$base/missing_target" || exit 1
ln -s -- .. "$base/above" || exit 1
ln -s -- "$base/nested" "$base/absolute" || exit 1
ln -s -- loop_right "$base/loop_left" || exit 1
ln -s -- loop_left "$base/loop_right" || exit 1
ln -s -- . "$base/here" || exit 1
ln -s -- here "$base/chain" || exit 1
ln -s -- .. "$base/nested/up" || exit 1
ln -s -- dir "$base/nested/root" || exit 1
