#!/usr/bin/env bash
set -euo pipefail

PLUGIN_NAME="SoundHack 3000"

rm -rf "$HOME/Library/Audio/Plug-Ins/Components/$PLUGIN_NAME.component"
rm -rf "$HOME/Library/Audio/Plug-Ins/VST3/$PLUGIN_NAME.vst3"
rm -rf "$HOME/Library/Audio/Plug-Ins/CLAP/$PLUGIN_NAME.clap"
rm -rf "$HOME/Library/Audio/Presets/Jardim Sonoro/$PLUGIN_NAME"

killall -9 AudioComponentRegistrar 2>/dev/null || true
echo "SoundHack 3000 has folded back into the spectrum."
