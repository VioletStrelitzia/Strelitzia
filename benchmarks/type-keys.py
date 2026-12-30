"""Send a known key sequence to the nested Weston test window only."""
import ctypes as c
import os
import sys
import time


def keys(text, period_ms):
    if 'xvfb-run' not in os.environ.get('XAUTHORITY', ''):
        raise RuntimeError('Expected the isolated X server')
    if not (1 <= period_ms <= 100 and text and len(text) <= 4096):
        raise ValueError('Invalid test sequence')
    if text != '--next-tab' and any(not ('a' <= ch <= 'z' or ch == '-') for ch in text):
        raise ValueError('Only simple test letters and deletion are supported')
    x = c.CDLL("libX11.so.6")
    test = c.CDLL("libXtst.so.6")
    x.XOpenDisplay.argtypes = [c.c_char_p]
    x.XOpenDisplay.restype = c.c_void_p
    x.XKeysymToKeycode.argtypes = [c.c_void_p, c.c_ulong]
    x.XKeysymToKeycode.restype = c.c_ubyte
    test.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
    x.XFlush.argtypes = [c.c_void_p]
    x.XCloseDisplay.argtypes = [c.c_void_p]
    display = x.XOpenDisplay(None)
    if not display:
        raise RuntimeError('No nested display')
    try:
        if text == '--next-tab':
            control = x.XKeysymToKeycode(display, 0xffe3)
            tab = x.XKeysymToKeycode(display, 0xff09)
            if not (control and tab and test.XTestFakeKeyEvent(display, control, 1, 0)):
                raise RuntimeError('Control key unavailable')
            try:
                x.XFlush(display)
                time.sleep(period_ms / 1000)
                staged = os.environ.get('VIOLET_TAB_STAGES') == '1'
                hold = int(os.environ.get('VIOLET_TAB_HOLD_MS', '0')) if staged else 0
                if not 0 <= hold <= 100:
                    raise ValueError('Expected a diagnostic hold of 0..100 ms')
                if staged:
                    wall = time.time_ns()
                start = time.monotonic_ns()
                for down in (1, 0):
                    if not test.XTestFakeKeyEvent(display, tab, down, 0):
                        raise RuntimeError('Tab key rejected')
                    if down and hold:
                        x.XFlush(display)
                        time.sleep(hold / 1000)
                x.XFlush(display)
                if staged:
                    print(start, wall, flush=True)
                else:
                    print(start, flush=True)
            finally:
                test.XTestFakeKeyEvent(display, control, 0, 0)
                x.XFlush(display)
            return
        mapping = {ch: x.XKeysymToKeycode(display, 0xff08 if ch == '-' else ord(ch))
                   for ch in set(text)}
        if not all(mapping.values()):
            raise RuntimeError('Key not mapped')
        stages = os.environ.get('VIOLET_INPUT_STAGES') == '1'
        for ch in text:
            code = mapping[ch]
            if stages:
                wall = time.time_ns()
            start = time.monotonic_ns()
            for down in (1, 0):
                if not test.XTestFakeKeyEvent(display, code, down, 0):
                    raise RuntimeError('Input rejected')
            x.XFlush(display)
            if stages:
                print(start, wall, flush=True)
            else:
                print(start, flush=True)
            time.sleep(period_ms / 1000)
    finally:
        x.XCloseDisplay(display)


if __name__ == '__main__':
    keys(sys.argv[1], int(sys.argv[2]))
