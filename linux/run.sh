#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

if [ ! -x "./StardewModUpdater" ]; then
    echo "Binary henüz derlenmemiş; derleme başlatılıyor..."
    ./build_linux.sh
fi

exec ./StardewModUpdater "$@"
