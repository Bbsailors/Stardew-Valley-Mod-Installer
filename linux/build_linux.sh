#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

echo "=== Stardew Mod Güncelleyici (Rust) — Linux Derleme ==="

if ! command -v cargo >/dev/null 2>&1; then
    echo "HATA: Rust (cargo) bulunamadı."
    echo "Kurmak için: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
    exit 1
fi

echo "Native Linux binary derleniyor (cargo build --release)..."
cargo build --release

cp target/release/StardewModUpdater ./StardewModUpdater
chmod +x ./StardewModUpdater

echo ""
echo "Tamamlandı! Çalıştırmak için: ./run.sh veya ./StardewModUpdater"
