#!/bin/sh
# Local English forced alignment. Keep model and Python packages outside the app.
set -eu
unset MISTRAL_API_KEY
root="$HOME/Library/Application Support/Glide/alignment-v1"
mkdir -p "$root"
"${PYTHON:-python3}" -m venv "$root/venv"
"$root/venv/bin/python" -I -m pip install --only-binary=:all: numpy==2.5.5 onnxruntime==1.32.0
model="$root/wav2vec2.onnx"
expected=cd5040c147381580ed73258143dd8e0c28e800a09e74ee42ee2b3e8cb4d760a3
verify() {
    [ "$(shasum -a 256 "$1" | cut -d ' ' -f 1)" = "$expected" ]
}
if [ ! -f "$model" ] || ! verify "$model"; then
    tmp=$(mktemp "$root/download.XXXXXXXX")
    trap 'rm -f "$tmp"' EXIT
    curl -q -fsSL --retry 2 -o "$tmp" \
        https://huggingface.co/Xenova/wav2vec2-base-960h/resolve/a19f851b3d42865797e410752b4c570c871e4825/onnx/model_quantized.onnx
    verify "$tmp" || { echo "Alignment model checksum mismatch" >&2; exit 1; }
    mv "$tmp" "$model"
fi
echo "Installed English speech alignment in $root"
