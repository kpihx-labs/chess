"""Exercise the real Crossterm executable in a PTY and capture decoded frames."""

import fcntl
import os
from pathlib import Path
import pty
import select
import struct
import subprocess
import termios
import time

from PIL import Image, ImageDraw, ImageFont
import pyte


PROOFS = Path(os.environ.get("PROOF_DIR", "work/proofs"))
FONT_ROOT = Path("/usr/share/fonts/truetype")
MONO = FONT_ROOT / "dejavu/DejaVuSansMono.ttf"
SYMBOLS = FONT_ROOT / "noto/NotoSansSymbols2-Regular.ttf"
BEGIN_FRAME = b"\x1b[?2026h"
END_FRAME = b"\x1b[?2026l"


def assert_synchronized(stream):
    _, *frames = stream.split(BEGIN_FRAME)
    assert frames and all(frame.count(END_FRAME) == 1 for frame in frames), stream


class Terminal:
    def __init__(self, columns, rows, args, monochrome=False):
        self.master, self.slave = pty.openpty()
        self.original = termios.tcgetattr(self.slave)
        self.screen = pyte.Screen(columns, rows)
        self.stream = pyte.ByteStream(self.screen)
        self.resize(columns, rows)
        env = os.environ | {"TERM": "xterm-256color", "COLORTERM": "truecolor"}
        env.pop("NO_COLOR", None)
        if monochrome:
            env["NO_COLOR"] = "1"
        self.child = subprocess.Popen(
            [os.environ.get("CHESS_BIN", "target/release/chess"), *args],
            stdin=self.slave, stdout=self.slave, stderr=self.slave, env=env,
        )

    def resize(self, columns, rows):
        self.screen.resize(rows, columns)
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, columns, 0, 0))

    def read(self, duration=0.15):
        until = time.monotonic() + duration
        output = bytearray()
        while time.monotonic() < until:
            if select.select([self.master], [], [], max(0, until - time.monotonic()))[0]:
                data = os.read(self.master, 65536)
                self.stream.feed(data)
                output.extend(data)
        return bytes(output)

    def send(self, keys, duration=0.15):
        os.write(self.master, keys)
        return self.read(duration)

    def expect(self, text):
        assert text in "\n".join(self.screen.display), (text, self.screen.display)

    def wait_for(self, text, timeout=5):
        until = time.monotonic() + timeout
        while text not in "\n".join(self.screen.display) and time.monotonic() < until:
            self.read()
        self.expect(text)

    def finish(self, key=b"q"):
        stream = self.send(key)
        assert self.child.wait(timeout=3) == 0
        assert b"\x1b[?1049l" in stream and b"\x1b[?25h" in stream
        assert b"\x1b[?1006l" in stream
        assert termios.tcgetattr(self.slave) == self.original

    def close(self):
        if self.child.poll() is None:
            self.child.terminate()
            self.child.wait(timeout=3)
        os.close(self.master)
        os.close(self.slave)

    def capture(self, name):
        lines = "\n".join(line.rstrip() for line in self.screen.display) + "\n"
        (PROOFS / f"{name}.txt").write_text(lines, encoding="utf-8")
        columns, rows = self.screen.columns, self.screen.lines
        cell_w, cell_h, pad = 11, 20, 13
        image = Image.new("RGB", (columns * cell_w + 2*pad, rows * cell_h + 2*pad), "#0f0f12")
        draw = ImageDraw.Draw(image)
        regular = ImageFont.truetype(str(MONO), 16)
        symbol = ImageFont.truetype(str(SYMBOLS), 21)

        def color(value, default):
            return f"#{value}" if len(value) == 6 and all(ch in "0123456789abcdef" for ch in value) else default

        for y in range(rows):
            for x in range(columns):
                cell = self.screen.buffer[y][x]
                left, top = x * cell_w + pad, y * cell_h + pad
                bg, fg = color(cell.bg, "#0f0f12"), color(cell.fg, "#eee9e1")
                if cell.reverse:
                    bg, fg = fg, bg
                draw.rectangle((left, top, left+cell_w-1, top+cell_h-1), fill=bg)
                if cell.data == "▀":
                    draw.rectangle((left, top, left+cell_w-1, top+cell_h//2-1), fill=fg)
                elif cell.data.strip():
                    font = symbol if any("♔" <= char <= "♟" for char in cell.data) else regular
                    draw.text((left+cell_w/2, top+cell_h/2), cell.data, anchor="mm", fill=fg, font=font)
        image.save(PROOFS / f"{name}.png")


def main():
    PROOFS.mkdir(parents=True, exist_ok=True)
    for name, columns, rows in (("wide", 152, 49), ("medium", 111, 34), ("compact", 43, 21), ("minimum", 24, 16)):
        terminal = Terminal(columns, rows, ["--vs", "human"])
        try:
            assert_synchronized(terminal.read())
            terminal.expect("White to move" if columns >= 43 else "White")
            terminal.capture(f"pieces-{name}")
            assert terminal.read(0.25) == b"", f"{name}: idle output"
            terminal.finish()
        finally:
            terminal.close()

    terminal = Terminal(111, 34, ["--vs", "human", "--time", "5+3"])
    try:
        stream = terminal.read()
        assert b"\x1b[?1049h" in stream and b"\x1b[?1006h" in stream
        assert b"48;2;" in stream, "Expected truecolor board cells"
        assert_synchronized(stream)
        terminal.expect("White to move")
        assert terminal.read(0.35) == b"", "Idle terminal must emit no output"
        delta = terminal.send(b" ")
        assert b"\x1b[2J" not in delta and len(delta) < len(stream) // 2
        assert_synchronized(delta)
        terminal.expect("•")
        terminal.send(b"kk ")
        terminal.expect("Black to move")
        terminal.expect("e4")
        clock_delta = terminal.read(1.15)
        assert_synchronized(clock_delta)
        assert b"\x1b[2J" not in clock_delta and len(clock_delta) < len(delta)
        # d7 and d5 at the wide board's SGR mouse coordinates.
        terminal.send(b"\x1b[<0;38;7M\x1b[<0;38;13M")
        terminal.expect("d5")
        terminal.expect("White to move")
        analysis_output = terminal.send(b"a")
        assert b"info currmove" not in analysis_output
        terminal.wait_for("Depth")
        terminal.capture("terminal-wide")
        terminal.send(b"[")
        terminal.expect("Review  1/2")
        terminal.send(b"\x1b")
        terminal.send(b"u")
        terminal.expect("Black to move")
        terminal.resize(43, 21)
        assert_synchronized(terminal.read())
        terminal.expect("White")
        terminal.expect("Q Quit")
        terminal.capture("terminal-compact")
        terminal.finish()
    finally:
        terminal.close()

    terminal = Terminal(84, 26, ["--vs", "human", "--fen", "7k/P7/8/8/8/8/8/7K w - - 0 1"])
    try:
        terminal.read()
        terminal.send(b"hhhhkkkkk k ")
        terminal.expect("Promote pawn")
        terminal.send(b"n")
        terminal.expect("Insufficient material")
        terminal.expect("a8=N")
        terminal.finish(b"\x03")
    finally:
        terminal.close()
    terminal = Terminal(43, 21, ["--vs", "human"], monochrome=True)
    try:
        stream = terminal.read()
        assert b"48;2;" not in stream
        assert terminal.screen.buffer[2][12].reverse != terminal.screen.buffer[2][15].reverse
        terminal.finish()
    finally:
        terminal.close()
    print("PTY: idle silence, synchronized differential clock and input updates, keyboard, SGR mouse, analysis, history, undo, resize, truecolor, monochrome, underpromotion, and restoration passed.")


if __name__ == "__main__":
    main()
