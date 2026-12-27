#!/bin/sh
# Copies an Android app into its shared repository as android/, with paths that fit there.
# Usage: tools/export-source.sh fireside|finch <checkout>
set -eu
D=$(cd "$(dirname "$0")/../.." && pwd)
rm -rf "$2/android"; mkdir "$2/android"
rsync -a --exclude build --exclude target --exclude .gradle --exclude .kotlin --exclude .idea --exclude dist --exclude jniLibs --exclude local.properties --exclude '*.jks' --exclude '*.keystore' --exclude keystore.properties "$D/$1-android/" "$2/android/"
grep -rlI "\.\./$1-rs/" "$2/android" | xargs sed -i "s#\.\./$1-rs/#../#g"
