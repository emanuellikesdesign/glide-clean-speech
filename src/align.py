"""Local CTC forced alignment of an existing English transcript."""
import json
import re
import sys
import wave

import numpy as np
import onnxruntime as ort

# Nonblank labels of Xenova/wav2vec2-base-960h, starting at index 4.
VOCAB = {c: n for n, c in enumerate("|ETAONIHSRDLUMWCFGYPBVK'XJQZ", 4)}


def emissions(session, audio, frames):
    # 20 ms per frame, with two seconds of context discarded at each seam.
    parts = []
    for start in range(0, len(audio) // 320, frames):
        left = max(0, start - 100)
        samples = audio[left * 320:(start + frames + 100) * 320]
        samples = (samples - samples.mean()) / max(samples.std(), 1e-6)
        logits = session.run(None, {"input_values": samples[None]})[0][0]
        parts.append(logits[start - left:start - left + frames])
    return np.concatenate(parts)


def align(scores, words):
    # A Viterbi path through the spelling with blanks between letters.
    # A skip over a blank is legal only between distinct letters.
    text = "|".join(words)
    labels = np.zeros(2 * len(text) + 1, dtype=int)
    labels[1::2] = [VOCAB[c] for c in text]
    if len(text) > len(scores) or len(labels) * len(scores) > 250_000_000:
        raise ValueError("Transcript too dense or too long to align safely")
    back = np.empty((len(scores), len(labels)), dtype=np.uint8)
    prev = np.full(len(labels), -np.inf)
    prev[0] = 0
    same = labels == np.roll(labels, 2)
    for frame, row in enumerate(scores):
        one = np.r_[-np.inf, prev[:-1]]
        two = np.r_[-np.inf, -np.inf, prev[:-2]]
        two[same] = -np.inf
        paths = np.stack([prev, one, two])
        back[frame] = paths.argmax(axis=0)
        prev = paths.max(axis=0) + row[labels]
    k = len(labels) - 2 + prev[-2:].argmax()
    if not np.isfinite(prev[k]):
        raise ValueError("Transcript could not be aligned")
    states = np.empty(len(scores), dtype=int)
    for frame in reversed(range(len(scores))):
        states[frame] = k
        k -= int(back[frame, k])
    bounds = []
    first = 1
    for word in words:
        stop = first + 2 * len(word) - 1
        a, b = np.searchsorted(states, [first, stop])
        bounds.append([int(a) * 20, int(b) * 20])
        first = stop + 3
    return np.array(bounds)


def main():
    with wave.open("track.wav") as f:
        audio = np.frombuffer(f.readframes(f.getnframes()), dtype="<i2").astype(np.float32)
    with open("words.json", encoding="utf8") as f:
        text = json.load(f)
    # Preserve indices for numerals and punctuation. Unknown tokens are
    # marked unreliable so they cannot be used as edit boundaries.
    spellings = [re.sub("[^A-Z']", "", w.upper().replace("’", "'")).strip("'") for w in text]
    words = [s or "A" for s in spellings]
    session = ort.InferenceSession(sys.argv[1], providers=["CPUExecutionProvider"])
    a, b = [align(emissions(session, audio, n), words) for n in (600, 850)]
    result = []
    for i, (start, end) in enumerate(a):
        reliable = bool(spellings[i]) and int(np.max(np.abs(a[i] - b[i]))) <= 60
        result.append([int(start), int(end), reliable])
    print(json.dumps(result))


main()
