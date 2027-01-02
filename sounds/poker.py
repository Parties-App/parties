#!/usr/bin/env python3
"""
Generate the three sounds of the poker: a card, chips, "your turn".

Needs nothing but Python, and makes the same files every time: the noise comes
from a generator of its own that begins with the same number.

Usage:
    python poker.py           # writes into plugins/poker/package/assets/sounds
    python poker.py folder    # writes into that folder

The files are what `docs/architecture/21-plugins.md` section 3 takes: 48 kHz,
mono, 16 bit. They are quieter than the sounds of the client (`generate.py`),
which are what somebody at a table must not miss.
"""

import math
import os
import struct
import sys
import wave

SAMPLE_RATE = 48000
SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
PACKAGE = os.path.join(SCRIPT_DIR, '..', 'plugins', 'poker', 'package', 'assets', 'sounds')

# ── Loudness: the highest sample of each file, where the client has 0.1 ──
CARD_PEAK = 0.08
CHIPS_PEAK = 0.09
TURN_PEAK = 0.075

# ── "Your turn" ──────────────────────────────────────────────────────────
# G4 -> D5: in the C major of the client's sounds, and D is in none of them.
G4, D5 = 67, 74


def frames(ms):
    return int(SAMPLE_RATE * ms / 1000)


def midi_to_hz(note):
    return 440.0 * 2.0 ** ((note - 69) / 12.0)


def noise(seed):
    """White noise between -1 and 1: a linear congruential generator."""
    state = seed
    while True:
        state = (state * 1103515245 + 12345) % 2 ** 31
        yield state / 2 ** 30 - 1.0


def edges(at, length, rise, fall):
    """Rises from zero and falls to zero, so that nothing clicks."""
    shape = 1.0
    if at < rise:
        shape = 0.5 - 0.5 * math.cos(math.pi * at / rise)
    left = length - 1 - at
    if left < fall:
        shape *= 0.5 - 0.5 * math.cos(math.pi * left / fall)
    return shape


def card():
    """A card that slides over the felt: noise in a band that sinks."""
    length = frames(95)
    source = noise(7)
    low = band = 0.0
    out = []
    for at in range(length):
        t = at / SAMPLE_RATE
        centre = 2200.0 + 3600.0 * math.exp(-t / 0.03)
        # A state variable filter, whose band-pass is taken.
        step = 2.0 * math.sin(math.pi * centre / SAMPLE_RATE)
        low += step * band
        high = next(source) - low - 1.1 * band
        band += step * high
        shape = math.exp(-t / 0.035) * edges(at, length, frames(6), frames(30))
        out.append(band * shape)
    return out


def chips():
    """Three chips that fall on each other. The partials are in no harmony."""
    clicks = [
        # start in ms, strength, how much higher than the first
        (0, 0.85, 1.0),
        (52, 1.0, 1.09),
        (118, 0.55, 0.96),
    ]
    partials = [(2310.0, 1.0, 0.016), (3770.0, 0.7, 0.011), (5390.0, 0.45, 0.008), (7150.0, 0.2, 0.005)]
    length = frames(205)
    out = [0.0] * length
    for start_ms, strength, higher in clicks:
        start = frames(start_ms)
        for at in range(length - start):
            t = at / SAMPLE_RATE
            sample = sum(
                amplitude * math.exp(-t / decay) * math.sin(2.0 * math.pi * hz * higher * t)
                for hz, amplitude, decay in partials)
            out[start + at] += strength * sample * edges(at, length - start, frames(0.5), frames(25))
    return out


def your_turn():
    """Two soft notes, the second while the first still sounds."""
    length = frames(430)
    out = [0.0] * length
    for start_ms, note, strength in [(0, G4, 0.75), (140, D5, 1.0)]:
        start = frames(start_ms)
        hz = midi_to_hz(note)
        for at in range(length - start):
            t = at / SAMPLE_RATE
            sample = math.sin(2.0 * math.pi * hz * t) + 0.12 * math.exp(-t / 0.06) * math.sin(4.0 * math.pi * hz * t)
            shape = math.exp(-t / 0.13) * edges(at, length - start, frames(10), frames(90))
            out[start + at] += strength * sample * shape
    return out


SOUNDS = {
    'card': (card, CARD_PEAK),
    'chips': (chips, CHIPS_PEAK),
    'turn': (your_turn, TURN_PEAK),
}


def write(samples, peak, path):
    """Writes the samples with their highest at `peak`, as 16-bit mono."""
    scale = peak * 32767 / max(abs(sample) for sample in samples)
    data = b''.join(struct.pack('<h', round(sample * scale)) for sample in samples)
    with wave.open(path, 'wb') as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(SAMPLE_RATE)
        file.writeframes(data)


def main():
    folder = sys.argv[1] if len(sys.argv) > 1 else PACKAGE
    os.makedirs(folder, exist_ok=True)
    for name, (make, peak) in SOUNDS.items():
        samples = make()
        write(samples, peak, os.path.join(folder, f'{name}.wav'))
        print(f'{name}: {1000 * len(samples) / SAMPLE_RATE:.0f} ms')


if __name__ == '__main__':
    main()
