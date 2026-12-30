"""Observe the first appearance of synthetic text in the isolated Weston window.

No images are written. Compare the same patch across time against the final
render, using signed horizontal edge contrast to tolerate compositor fading.
"""
import ctypes as c
import itertools
import json
import os
import select
import sys
import time


class Image(c.Structure):
    _fields_ = [
        ('width', c.c_int), ('height', c.c_int),
        ('offset', c.c_int), ('format', c.c_int), ('data', c.c_void_p),
        ('byte_order', c.c_int), ('unit', c.c_int), ('bit_order', c.c_int),
        ('pad', c.c_int), ('depth', c.c_int), ('stride', c.c_int), ('bpp', c.c_int),
    ]


def measure():
    if 'xvfb-run' not in os.environ.get('XAUTHORITY', ''):
        raise RuntimeError('Use the nested desktop from tools/wayland')
    x11 = c.CDLL("libX11.so.6")
    x11.XOpenDisplay.argtypes = [c.c_char_p]
    x11.XOpenDisplay.restype = c.c_void_p
    x11.XGetImage.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_int, c.c_uint,
                             c.c_uint, c.c_ulong, c.c_int]
    x11.XGetImage.restype = c.POINTER(Image)
    x11.XDestroyImage.argtypes = [c.POINTER(Image)]
    x11.XCloseDisplay.argtypes = [c.c_void_p]
    display = x11.XOpenDisplay(None)
    if not display:
        raise RuntimeError('Missing display')
    window = int(sys.argv[1])
    # The top left of the workbench contains the folder and sidebar title.
    # For documents sample below the chrome where the first paragraphs appear.
    box = (96, 92, 696, 156) if sys.argv[2] == 'empty' else (410, 252, 668, 148)

    def patch():
        frame = x11.XGetImage(display, window, *box, c.c_ulong(-1), 2)
        if not frame:
            raise RuntimeError('Missing compositor frame')
        try:
            v = frame.contents
            if v.bpp != 32 or v.byte_order != 0 or v.stride != box[2] * 4 or v.height != box[3]:
                raise RuntimeError('Expected little-endian packed XRGB on Xvfb')
            return c.string_at(v.data, v.stride * v.height)[1::4]
        finally:
            x11.XDestroyImage(frame)

    try:
        initial = patch()
        frames = []
        times = []
        print('ready', flush=True)
        while not select.select([sys.stdin], [], [], .003)[0]:
            pixels = patch()
            instant = time.monotonic_ns()
            times.append(instant)
            if (frames[-1][1] if frames else initial) != pixels:
                frames.append((instant, pixels))
            if len(times) > 2000:
                raise RuntimeError('No completion signal')
        start = int(sys.stdin.readline())
    finally:
        x11.XCloseDisplay(display)
    if not frames:
        raise RuntimeError('No changes visible')
    final = frames[-1][1]
    edges = []
    for i in range(len(final) - 1):
        if (i + 1) % box[2] == 0:
            continue
        delta = final[i] - final[i+1]
        if abs(delta) >= 48 and abs(initial[i] - initial[i+1]) <= 8:
            edges.append((i, 1 if delta > 0 else -1, abs(delta)))
    if len(edges) < 80:
        raise RuntimeError('Too few foreground edges')
    first = settled = None
    for instant, pixels in frames:
        matches = close = 0
        for at, sign, strength in edges:
            diff = (pixels[at] - pixels[at + 1]) * sign
            matches += diff * 4 >= strength
            close += abs(diff - strength) <= 8
        if first is None and matches >= .70 * len(edges):
            first = instant
        if settled is None and close >= .95 * len(edges):
            settled = instant
    if first is None or settled is None or first < start:
        raise RuntimeError('Invalid capture boundaries')
    gaps = sorted((b - a) / 1e6 for a, b in itertools.pairwise(times))
    return {
        'visible_ms': round((first - start) / 1e6, 3),
        'settled_ms': round((settled - start) / 1e6, 3),
        'edge_count': len(edges),
        'sample_count': len(times),
        'period_ms': round(gaps[len(gaps) // 2], 3),
        'max_gap_ms': round(max(gaps), 3),
    }


if __name__ == '__main__':
    print(json.dumps(measure()), flush=True)
