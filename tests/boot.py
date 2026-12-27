#!/usr/bin/env python3
# Copyright 2026 Florian Schuele
# SPDX-License-Identifier: Apache-2.0
"""Boots an image in QEMU without a window and checks the messages of the kernel
on the serial port.

usage: boot.py EXPECTED KERNEL QEMU [QEMU_OPTION...]

A file in tests/expected/ lists the messages, one pattern per line, as Python
reads patterns. The last one ends the test. A restart ends QEMU, a hang ends at
the time limit, which is BOOT_TIMEOUT seconds from the environment, or 180.
Measurements go to the file that MEASUREMENTS names, or to build/measurements.log.

A line that starts with "!" is a pattern for a message that must not appear.

A line "=X,Y RRGGBB" names the colour that a pixel of the screen must have at the
end.

A line that starts with "@" is a pattern for a line of text on the screen. At the
end of the test, the runner takes a picture of the screen and reads the text in it,
with the font that the system uses: white characters in cells of 8 x 16 pixels.

A line "# QEMU ends by itself" is for a test in which the system switches the
machine off. The last message then does not end the test, and the test fails if
QEMU is still running at the time limit.

A line such as "# Keys: shift-a b ret" lists keys to press once the keyboard
driver is ready. A line "# Keys after: PATTERN" in front of it names another
message to wait for. A file can have several such pairs. The keys of each one are
pressed when its message has appeared after the keys before it were pressed. The
names are those of the "sendkey" command of QEMU. Three more things can stand between
them: "mouse-move:RIGHT:DOWN" moves the mouse by so many steps,
"mouse-button:N" holds down the buttons whose bits are set in N, 0 for none, and
"wait:SECONDS" presses nothing for a while, for what shows on the screen only.
"""

import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NAME_ADDRESSES = ROOT / "tools" / "name-addresses.py"
FONT = ROOT / "third_party" / "spleen" / "spleen-8x16.bdf"
FONT_WIDTH, FONT_HEIGHT = 8, 16
# The build can name another file for the measurements.
MEASUREMENTS = Path(os.environ.get("MEASUREMENTS", ROOT / "build" / "measurements.log"))

# After any of these messages, the kernel stops.
END = "Larix cannot start|The system is halted|Another crash"
# Tests print these when something happens that must not happen.
WRONG = "NOT STOPPED|WRONG RESULT|WOKE UP"
MEASUREMENT = r"^(speed|blocked|windows): .* ns"
KEYBOARD_READY = "^keyboard: ready"
TIME_BETWEEN_LOOKS = 0.2
TIME_AFTER_MOUSE = 0.1


class Expected:
    """What a file in tests/expected/ asks for."""

    def __init__(self, path):
        self.patterns = []
        self.forbidden = []
        self.on_screen = []
        self.pixels = []
        self.ends_itself = False
        # Pairs of a message to wait for and the keys to press then.
        self.keys = []
        after = KEYBOARD_READY
        for line in Path(path).read_text(encoding="utf-8").splitlines():
            if line == "# QEMU ends by itself":
                self.ends_itself = True
            elif line.startswith("# Keys: "):
                self.keys.append((after, line.removeprefix("# Keys: ").split()))
                after = KEYBOARD_READY
            elif line.startswith("# Keys after: "):
                after = line.removeprefix("# Keys after: ")
            elif line.startswith("!"):
                self.forbidden.append(line[1:])
            elif line.startswith("@"):
                self.on_screen.append(line[1:])
            elif line.startswith("="):
                place, colour = line[1:].split()
                x, y = place.split(",")
                self.pixels.append((int(x), int(y), colour.lower()))
            elif line and not line.startswith("#"):
                self.patterns.append(line)


def found(pattern, lines):
    """Whether a pattern matches one of the lines."""
    compiled = re.compile(pattern)
    return any(compiled.search(line) for line in lines)


def read_lines(path):
    """The lines of a log. It can contain any bytes."""
    text = path.read_bytes().decode("utf-8", errors="surrogateescape")
    return text.replace("\r", "").splitlines()


def visible(line):
    """A line with its control characters made visible, as "cat -v" shows them."""

    def shown(character):
        if character.isprintable():
            return character
        if ord(character) < 0x80:
            return "^" + chr(ord(character) ^ 0x40)
        return "?"

    return "".join(shown(character) for character in line)


def read_font():
    """Returns the character for each picture of a character in the font: 16 bytes,
    one for each line of pixels."""
    characters = {}
    code = 0
    rows = None
    for line in FONT.read_text(encoding="ascii", errors="replace").splitlines():
        words = line.split()
        if not words:
            continue
        if words[0] == "ENCODING":
            code = int(words[1])
        elif words[0] == "BITMAP" and 32 <= code <= 126:
            rows = []
        elif words[0] == "ENDCHAR" and rows is not None:
            characters[bytes(rows)] = chr(code)
            rows = None
        elif rows is not None:
            rows.append(int(words[0], 16))
    return characters


def read_picture(path):
    """Returns the width, the height and the bytes of a picture that QEMU has written
    in the PPM format, three bytes for each pixel. Without a picture, all are 0 or
    empty."""
    if not Path(path).exists():
        return 0, 0, b""
    data = Path(path).read_bytes()
    # The header: "P6", the width, the height and the largest value, as text.
    fields = data.split(maxsplit=4)
    if len(fields) != 5 or fields[0] != b"P6":
        return 0, 0, b""
    return int(fields[1]), int(fields[2]), fields[4]


def colour_at(picture, x, y):
    """The colour of a pixel as six hexadecimal digits, or nothing outside."""
    width, height, pixels = picture
    if x >= width or y >= height:
        return ""
    return pixels[3 * (y * width + x) :][:3].hex()


def read_screen(picture):
    """Returns the lines of text in a picture of the screen. A cell that shows no
    character of the font becomes "?".

    Most text stands in rows that start at a multiple of the height of a character.
    Text in the middle of a button or a bar starts half a row lower. So the lines
    are read a second time from there, and come after the others."""
    width, height, pixels = picture
    characters = read_font()
    lines = []
    tops = list(range(0, height - FONT_HEIGHT + 1, FONT_HEIGHT))
    tops += list(range(FONT_HEIGHT // 2, height - FONT_HEIGHT + 1, FONT_HEIGHT))
    for top in tops:
        text = ""
        for left in range(0, width - FONT_WIDTH + 1, FONT_WIDTH):
            rows = []
            for y in range(top, top + FONT_HEIGHT):
                bits = 0
                for x in range(left, left + FONT_WIDTH):
                    # A pixel has three bytes. Text is white, so all three are
                    # high. On a red background, only the first one is.
                    place = 3 * (y * width + x)
                    bits = bits << 1 | (min(pixels[place : place + 3]) > 127)
                rows.append(bits)
            text += characters.get(bytes(rows), "?")
        lines.append(text.rstrip())
    return lines


def take_picture(qemu, path):
    """Lets QEMU write a picture of the screen, and waits until it is complete."""
    # What was printed last may still be on its way to the screen.
    time.sleep(0.5)
    qemu.stdin.write(f"screendump {path}\n".encode())
    qemu.stdin.flush()
    size = -1
    for _ in range(50):
        time.sleep(0.1)
        now = path.stat().st_size if path.exists() else -1
        if now > 0 and now == size:
            return
        size = now


def run_qemu(command, expected, serial, qemu_log, picture):
    """Lets QEMU run until the last message appears, the kernel stops, QEMU ends
    or the time is over. Returns whether QEMU has ended by itself."""
    limit = time.monotonic() + float(os.environ.get("BOOT_TIMEOUT", "180"))
    keys = list(expected.keys)
    # How many lines there were when the last keys were pressed, and the last one of
    # them. It can still grow, as a prompt does when something is typed after it.
    pressed_at = 0
    last_line = None
    last = expected.patterns[-1] if expected.patterns else END
    command = command + ["-display", "none", "-serial", f"file:{serial}", "-monitor", "stdio"]
    with open(qemu_log, "wb") as errors:
        qemu = subprocess.Popen(
            command, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=errors
        )
        try:
            while time.monotonic() < limit and qemu.poll() is None:
                lines = read_lines(serial)
                if (found(last, lines) and not expected.ends_itself) or found(END, lines):
                    break
                new = lines[pressed_at:]
                if pressed_at > 0 and lines[pressed_at - 1] != last_line:
                    new = lines[pressed_at - 1 :]
                if keys and found(keys[0][0], new):
                    for key in keys.pop(0)[1]:
                        kind, _, numbers = key.partition(":")
                        if kind == "wait":
                            time.sleep(float(numbers))
                            continue
                        command = f"sendkey {key}"
                        if kind == "mouse-move":
                            command = "mouse_move " + numbers.replace(":", " ")
                        elif kind == "mouse-button":
                            command = "mouse_button " + numbers
                        try:
                            qemu.stdin.write(f"{command}\n".encode())
                            qemu.stdin.flush()
                        except BrokenPipeError:
                            # A key or a click before this one has switched the
                            # machine off.
                            break
                        if kind.startswith("mouse-"):
                            # The mouse of QEMU keeps only a few reports. Those
                            # that find no room are lost, so the system gets time
                            # to fetch each one.
                            time.sleep(TIME_AFTER_MOUSE)
                    pressed_at = len(lines)
                    last_line = lines[-1] if lines else None
                time.sleep(TIME_BETWEEN_LOOKS)
            ended = qemu.poll() is not None
            if (expected.on_screen or expected.pixels) and not ended:
                take_picture(qemu, picture)
            return ended
        finally:
            qemu.kill()
            qemu.wait()


def note_measurements(lines):
    """Prints the measurements of a test, and keeps them in a file that holds the
    newest value of each one."""

    def kind(line):
        return re.sub(r"[0-9]+", "N", line)

    # Of several measurements of one kind, the last one counts.
    new = list({kind(line): line for line in lines if re.search(MEASUREMENT, line)}.values())
    if not new:
        return
    for line in new:
        print(line)

    kinds = {kind(line) for line in new}
    old = []
    if MEASUREMENTS.exists():
        old = MEASUREMENTS.read_text(encoding="utf-8").splitlines()
    kept = [line for line in old if kind(line) not in kinds]
    MEASUREMENTS.parent.mkdir(parents=True, exist_ok=True)
    MEASUREMENTS.write_text("".join(line + "\n" for line in kept + new), encoding="utf-8")


def main():
    if len(sys.argv) < 4:
        print(f"usage: {sys.argv[0]} EXPECTED KERNEL QEMU [QEMU_OPTION...]", file=sys.stderr)
        return 2
    expected_path, kernel = sys.argv[1], sys.argv[2]
    name = f"{Path(expected_path).name} test"
    expected = Expected(expected_path)

    with tempfile.TemporaryDirectory() as directory:
        serial = Path(directory) / "serial.log"
        qemu_log = Path(directory) / "qemu.log"
        serial.write_bytes(b"")
        picture = Path(directory) / "screen.ppm"
        ended_itself = run_qemu(sys.argv[3:], expected, serial, qemu_log, picture)
        picture = read_picture(picture)
        screen = read_screen(picture)
        named = subprocess.run(
            [sys.executable, NAME_ADDRESSES, kernel],
            input=serial.read_bytes(),
            capture_output=True,
            check=False,
        )
        lines = named.stdout.decode("utf-8", errors="surrogateescape").splitlines()
        qemu_lines = read_lines(qemu_log)

    failed = False
    if expected.ends_itself and not ended_itself:
        print(f"{name}: the machine was not switched off", file=sys.stderr)
        failed = True
    for pattern in expected.patterns:
        if not found(pattern, lines):
            print(f"{name}: missing message: {pattern}", file=sys.stderr)
            failed = True
    for pattern in expected.forbidden:
        if found(pattern, lines):
            print(f"{name}: message that must not appear: {pattern}", file=sys.stderr)
            failed = True
    for pattern in expected.on_screen:
        if not found(pattern, screen):
            print(f"{name}: missing on the screen: {pattern}", file=sys.stderr)
            failed = True
    for x, y, colour in expected.pixels:
        if colour_at(picture, x, y) != colour:
            found_colour = colour_at(picture, x, y) or "nothing"
            print(f"{name}: the pixel at {x},{y} is {found_colour}, not {colour}", file=sys.stderr)
            failed = True
    for line in lines:
        if re.search(WRONG, line):
            print(visible(line), file=sys.stderr)
            failed = True

    if failed:
        print(f"{name}: FAILED", file=sys.stderr)
        for line in qemu_lines + lines:
            print(visible(line), file=sys.stderr)
        if expected.on_screen:
            print("The screen shows:", file=sys.stderr)
            for line in screen:
                if line:
                    print("  " + line, file=sys.stderr)
        return 1
    print(f"{name}: passed")
    # Measurements are part of the result.
    note_measurements(lines)
    return 0


if __name__ == "__main__":
    sys.exit(main())
