#!/usr/bin/env python3
"""Counts cursor shape changes while the pointer holds still (X11, XFixes).

Moves the pointer to each point of a grid inside a window, keeps it there
for --dwell seconds, and polls the shape the X server shows (its cursor
serial). A still pointer should keep one shape; more than one change at a
point is the flicker of issue #76. Prints one line per point that changed,
then a summary line, and exits 1 when any point flickered.

Needs python3-xlib and xdotool. Usage:
  cursor-flicker-probe.py --window <id> --x0 0 --x1 320 --y0 28 --y1 260 --step 20
"""
import argparse
import subprocess
import sys
import time

from Xlib import display

# How long the pointer stays at a point before counting starts: the app's
# first frame after a move may change the shape once, which is not flicker.
SETTLE_S = 0.08
# How often the server's cursor is read.
POLL_S = 0.004
# Changes at one still point that count as flicker (one is a late update).
FLICKER_CHANGES = 2


def cursor_serial(disp, root):
    return disp.xfixes_get_cursor_image(root).cursor_serial


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--window", required=True, help="X window id (xdotool search)")
    for name, default in (("x0", 0), ("x1", 320), ("y0", 0), ("y1", 260), ("step", 20)):
        ap.add_argument("--" + name, type=int, default=default)
    ap.add_argument("--dwell", type=float, default=0.3)
    args = ap.parse_args()

    disp = display.Display()
    if not disp.has_extension("XFIXES"):
        print("XFIXES extension not available", file=sys.stderr)
        return 2
    disp.xfixes_query_version()
    root = disp.screen().root

    points = flickering = 0
    worst = (0, None)
    # Every shape seen anywhere: more than one proves the probe sees the
    # cursor change (a button's hand, the arrow elsewhere), so a scan with no
    # flicker means none, not a blind probe.
    seen = set()
    for y in range(args.y0, args.y1 + 1, args.step):
        for x in range(args.x0, args.x1 + 1, args.step):
            subprocess.run(
                ["xdotool", "mousemove", "--window", args.window, str(x), str(y)],
                check=True,
            )
            time.sleep(SETTLE_S)
            last = cursor_serial(disp, root)
            changes = 0
            shapes = {last}
            end = time.monotonic() + args.dwell
            while time.monotonic() < end:
                serial = cursor_serial(disp, root)
                if serial != last:
                    changes += 1
                    shapes.add(serial)
                    last = serial
                time.sleep(POLL_S)
            seen |= shapes
            points += 1
            if changes >= FLICKER_CHANGES:
                flickering += 1
                print(f"flicker x={x} y={y} changes={changes} shapes={len(shapes)}", flush=True)
            if changes > worst[0]:
                worst = (changes, (x, y))
    print(
        f"summary points={points} flickering={flickering} "
        f"worst={worst[0]} at={worst[1]} dwell={args.dwell}s shapes_seen={len(seen)}",
        flush=True,
    )
    return 1 if flickering else 0


if __name__ == "__main__":
    sys.exit(main())
