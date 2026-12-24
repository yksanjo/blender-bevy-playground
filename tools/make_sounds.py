"""Synthesises the sound effects into assets/sounds. Needs numpy and ffmpeg.

Only needed to change them; the results are kept in the project.
"""

import pathlib
import subprocess

import numpy as np

RATE = 44100
OUT = pathlib.Path(__file__).resolve().parent.parent / "assets" / "sounds"
rng = np.random.default_rng(7)


def t(seconds):
    return np.arange(int(RATE * seconds)) / RATE


def noise(seconds, smooth=1):
    raw = rng.uniform(-1, 1, len(t(seconds)) + smooth)
    out = np.convolve(raw, np.ones(smooth) / smooth, "valid")[: len(t(seconds))]
    return out / np.abs(out).max()


def sweep(seconds, start, end):
    return np.sin(2 * np.pi * np.cumsum(np.geomspace(start, end, len(t(seconds)))) / RATE)


def fade(sound, speed):
    return sound * np.exp(-speed * np.arange(len(sound)) / RATE)


def tones(notes, each):
    return np.concatenate([fade(sweep(each, n, n) + 0.3 * sweep(each, 2 * n, 2 * n), 7) for n in notes])


sounds = {
    "shot": fade(noise(0.18, 3), 32) + 0.7 * fade(sweep(0.18, 420, 90), 26),
    "heavy_shot": fade(noise(0.45, 9), 13) + fade(sweep(0.45, 190, 40), 10),
    "enemy_shot": fade(sweep(0.25, 1100, 260), 15) + 0.2 * fade(noise(0.25, 2), 30),
    "reload": np.concatenate([fade(noise(0.14, 4), 45), np.zeros(6000), fade(noise(0.14, 2), 55)]),
    "explosion": fade(noise(1.3, 28), 3.6) + fade(sweep(1.3, 110, 28), 4),
    "enemy_down": fade(sweep(0.4, 520, 60), 8) + 0.5 * fade(noise(0.4, 12), 11),
    "hurt": fade(sweep(0.22, 210, 95), 13) + 0.5 * fade(noise(0.22, 16), 18),
    "pickup": tones([660, 990], 0.12),
    "door": fade(noise(1.1, 40), 2.2) * (0.7 + 0.3 * np.sin(2 * np.pi * 22 * t(1.1))),
    "win": tones([523, 659, 784, 1047], 0.17),
    "lose": tones([392, 330, 262, 196], 0.22),
}

OUT.mkdir(parents=True, exist_ok=True)
for name, sound in sounds.items():
    sound = np.concatenate([sound, np.zeros(1000)])
    pcm = (0.85 * sound / np.abs(sound).max() * 32767).astype("<i2").tobytes()
    # fmt: off
    subprocess.run(
        ["ffmpeg", "-y", "-loglevel", "error", "-f", "s16le", "-ar", str(RATE), "-ac", "1", "-i", "-",
         "-ac", "2", "-c:a", "vorbis", "-strict", "-2", str(OUT / f"{name}.ogg")],
        input=pcm, check=True,
    )
    # fmt: on
