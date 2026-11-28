#!/usr/bin/env python3
"""Generate the 2d-platformer's original audio assets.

Every clip is synthesised from scratch (no third-party assets, no external
toolchain) so the sample stays redistributable and Unity-openable. Run from
the repository root:

    python3 samples/2d-platformer/Tools/generate_audio.py

The generated files are committed next to this script's output directory
(`samples/2d-platformer/Assets/Audio/`); re-running it reproduces them byte
for byte.
"""

from __future__ import annotations

import math
import struct
import wave
from pathlib import Path

SAMPLE_RATE = 22050
OUTPUT_DIR = Path(__file__).resolve().parent.parent / "Assets" / "Audio"


def write_wav(path: Path, samples: list[float], sample_rate: int = SAMPLE_RATE) -> None:
    frames = bytearray()
    for value in samples:
        clamped = max(-1.0, min(1.0, value))
        frames += struct.pack("<h", int(round(clamped * 32767.0)))
    with wave.open(str(path), "wb") as handle:
        handle.setnchannels(1)
        handle.setsampwidth(2)
        handle.setframerate(sample_rate)
        handle.writeframes(bytes(frames))


def footstep() -> list[float]:
    """A short scuffed thump: filtered noise over a low body tone."""
    duration = 0.11
    count = int(SAMPLE_RATE * duration)
    samples: list[float] = []
    noise_state = 0.0
    for index in range(count):
        time = index / SAMPLE_RATE
        # Deterministic pseudo-noise (a plain LCG keeps the output reproducible).
        noise_state = (noise_state * 1103515245.0 + 12345.0) % 2147483648.0
        noise = (noise_state / 1073741824.0) - 1.0
        body = math.sin(2.0 * math.pi * 110.0 * time) * math.exp(-38.0 * time)
        scuff = noise * math.exp(-46.0 * time)
        samples.append(0.55 * body + 0.30 * scuff)
    return samples


def ember_chime() -> list[float]:
    """A bell-like chime: three inharmonic partials with exponential decay."""
    duration = 0.6
    count = int(SAMPLE_RATE * duration)
    partials = ((880.0, 1.0, 5.0), (1320.0, 0.45, 7.0), (1760.0, 0.22, 9.0))
    samples: list[float] = []
    for index in range(count):
        time = index / SAMPLE_RATE
        value = 0.0
        for frequency, amplitude, decay in partials:
            value += amplitude * math.sin(2.0 * math.pi * frequency * time) * math.exp(-decay * time)
        samples.append(0.45 * value)
    return samples


def music_loop() -> list[float]:
    """A gapless eight-bar loop: a bass pulse under a pentatonic arpeggio."""
    bars = 8
    beats_per_bar = 4
    seconds_per_beat = 0.25
    duration = bars * beats_per_bar * seconds_per_beat
    count = int(round(duration * SAMPLE_RATE))
    # A minor pentatonic figure, one note per eighth beat.
    notes = (220.0, 261.63, 293.66, 329.63, 392.0, 440.0)
    samples: list[float] = []
    for index in range(count):
        time = index / SAMPLE_RATE
        eighth = int(time / (seconds_per_beat / 2.0))
        frequency = notes[eighth % len(notes)]
        phase = time % (seconds_per_beat / 2.0)
        lead = 0.30 * math.sin(2.0 * math.pi * frequency * time) * math.exp(-9.0 * phase)
        bass_frequency = 110.0 if (eighth // 4) % 2 == 0 else 146.83
        bass_phase = time % seconds_per_beat
        bass = 0.24 * math.sin(2.0 * math.pi * bass_frequency * time) * math.exp(-3.0 * bass_phase)
        samples.append(lead + bass)
    return samples


def main() -> None:
    OUTPUT_DIR.mkdir(parents=True, exist_ok=True)
    for name, samples in (
        ("Footstep.wav", footstep()),
        ("EmberChime.wav", ember_chime()),
        ("MusicLoop.wav", music_loop()),
    ):
        write_wav(OUTPUT_DIR / name, samples)
        print(f"wrote {OUTPUT_DIR / name} ({len(samples)} frames)")


if __name__ == "__main__":
    main()
