#!/usr/bin/env python3
"""Capture the real TUI on Unix. Install pyte and Pillow with python3 -m pip.

Use a setup.sh from the same revision as --binary. Batch captures with repeated
--size and --scenario arguments and --out-dir. --dump-text writes to stdout.

  python3 demos/capture.py --list
  python3 demos/capture.py --binary PATH --all --out-dir DIR     # every scenario, 4 sizes
  python3 demos/capture.py --binary PATH --scenario workspace --size 100x30 --out-dir DIR

--all expands to every scenario at 50x20, 100x30, 120x38 and 200x50 unless --size is given.
Glyphs missing from the primary font fall back per glyph (Menlo, Apple Symbols, Arial
Unicode, STIX, DejaVu), then to a box. Synthetic sandbox only; it is removed afterwards.
"""

import argparse
import errno
import fcntl
import os
import pty
import re
import select
import shutil
import signal
import struct
import subprocess
import sys
import termios
import time
from contextlib import contextmanager
from datetime import datetime, timezone
from functools import lru_cache
from pathlib import Path


SETUP = Path(__file__).with_name("setup.sh")
# Running console clocks redraw on a 100 ms tick.
QUIET = 0.06
TIMEOUT = int(os.environ.get("AOC_CAPTURE_TIMEOUT", "120"))
KEYS = {
    "Enter": b"\r", "Esc": b"\x1b", "Tab": b"\t", "Ctrl+K": b"\x0b",
    "Up": b"\x1b[A", "Down": b"\x1b[B", "Right": b"\x1b[C", "Left": b"\x1b[D",
}
# The "Project loaded" notice is hidden on the dashboard; wait for the loading status to clear.
PROJECT = [("wait", r"(?s)\A(?!.*Loading project registry).*unfinished")]
DAY_1 = PROJECT + [("keys", "Tab"), ("edition", 2024), ("day", 1)]
DAY_2 = DAY_1 + [("keys", "Down")]
RUN = [("keys", "r"), ("wait", r"Ran OK")]
SCENARIOS = {
    # Each entry starts a new TUI. A blank snapshot name uses the scenario's name.
    "dashboard": ("project", DAY_1 + [("keys", "Tab"), ("snapshot", "")]),
    "demo-dashboard": ("demo", [("wait", "DEMO"), ("keys", "Tab"), ("snapshot", "")]),
    "workspace": ("project", DAY_1 + RUN + [
        ("snapshot", ""), ("keys", "d"), ("wait", r"Day 01.*Result"), ("snapshot", "results"),
        ("keys", "Esc"),
        ("keys", "t"), ("wait", r"2 passed"), ("snapshot", "tests"),
    ]),
    "stale-and-error": ("project", DAY_2 + [
        ("edit", "working-part-two"), ("keys", "r"), ("wait", r"Ran OK"),
        ("edit", "restore-day-two"), ("keys", "R"),
        ("wait", r"Failed 2024 / Day 02"), ("snapshot", "panic-diagnostics"),
        ("keys", "Esc Enter Down"), ("snapshot", ""),
        ("keys", "Esc t"), ("wait", r"1 failed"), ("snapshot", "failing-test"),
        ("keys", "Esc"), ("edit", "compile-error"), ("keys", "r"),
        ("wait", r"Run failed|could not compile"), ("snapshot", "compile-error"),
        ("edit", "working-part-two"), ("keys", "R"),
        ("wait", r"Ran OK"), ("snapshot", "recovered"),
    ]),
    "watch-live-console": ("project", DAY_1 + RUN + [
        ("keys", "W"), ("wait", r"Watching"), ("keys", "l"),
        ("edit", "watch-output"), ("wait", r"\bRunning\b"), ("snapshot", ""),
        ("wait", r"demo: counting lanterns"), ("snapshot", "watch-console-output"),
        ("keys", "Esc D"), ("wait", r"Day 01.*Result"), ("keys", "W"),
    ]),
    "benchmark": ("project", DAY_1 + [
        ("keys", "b"), ("wait", r"Iterations"), ("keys", "s"),
        ("wait", r"Benchmark finished|Summary: \d+/\d+ completed"), ("snapshot", ""),
        ("keys", "h"), ("wait", r"0000000c|12-04"), ("snapshot", "benchmark-history"),
        ("keys", "Down Enter"), ("wait", r"faster|slower|verdict"),
        ("snapshot", "benchmark-compare"),
    ]),
    "palette": ("project", DAY_1 + RUN + [
        ("keys", ":"), ("wait", "Command palette"), ("snapshot", ""),
    ]),
    "welcome": ("empty", [
        ("wait", "Welcome"), ("snapshot", ""),
        ("keys", "i"), ("wait", "Initialize project"), ("snapshot", "init-confirmation"),
        ("keys", "h"), ("wait", r"\[x\] h\s+Add privacy"), ("keys", "h y"),
        ("wait", "No registered solvers yet"), ("snapshot", "initialized"),
    ]),
    "create-solver": ("project", DAY_1 + [
        ("keys", "Down Down Down n"), ("wait", r"[Cc]reate.*solver"),
        ("keys", "y"), ("wait", r"Created solver for 2024 / Day 04"), ("snapshot", ""),
    ]),
    "cancel": ("project", DAY_1 + RUN + [
        ("edit", "watch-output"), ("keys", "R l"), ("wait", r"\bRunning\b"),
        ("keys", "x"), ("wait", "Cancelled"), ("snapshot", ""),
    ]),
    "submission": ("project", DAY_1 + RUN + [
        ("keys", "S"), ("wait", "Submit in your browser"), ("snapshot", ""),
    ]),
    "calendar": ("project", PROJECT + [
        ("keys", "Left Enter"), ("wait", "SEASON / "), ("snapshot", ""),
    ]),
    "mouse": ("project", DAY_1 + [
        ("keys", "Tab"), ("click", "Puzzles"), ("wait", "SEASON / "),
        ("keys", "Ctrl+K"), ("wait", "Command palette"), ("text", "test"),
        ("wait", "Run native tests"), ("snapshot", ""),
    ]),
}


REVIEW_SIZES = [(50, 20), (100, 30), (120, 38), (200, 50)]


def terminal_size(value):
    match = re.fullmatch(r"([0-9]+)x([0-9]+)", value)
    if match:
        cols, rows = map(int, match.groups())
        if 28 <= cols <= 512 and 10 <= rows <= 256:
            return cols, rows
    raise argparse.ArgumentTypeError("use COLSxROWS between 28x10 and 512x256")


@contextmanager
def sandbox(setup, binary):
    # setup.sh itself seeds the synthetic runner/cache in a clean environment.
    command = ["/bin/bash", str(setup), str(binary)]
    toolchain_env = {name: os.environ[name] for name in (
        "HOME", "PATH", "CARGO_HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN", "AOC_DEMO_TARGET_DIR",
    ) if name in os.environ}
    complete = subprocess.run(command, capture_output=True, text=True, cwd=setup.parent,
                              env=toolchain_env)
    if complete.returncode:
        raise RuntimeError(f"demo setup failed ({complete.returncode}):\n{complete.stderr}")
    root = Path(complete.stdout.strip()).resolve()
    # Guard before rmtree: accept only the private (0700) mktemp directory setup.sh creates.
    if root.parent != Path("/tmp").resolve() or not root.name.startswith("aoc-demo."):
        raise RuntimeError("setup.sh did not return a demo directory under /tmp")
    try:
        # Read the exports without inheriting the caller's session, proxies or config.
        environment = subprocess.check_output(
            ["/bin/bash", "--noprofile", "--norc", "-c", '. "$1" && exec /usr/bin/env -0',
             "capture", str(root / "env.sh")],
            env={"PATH": os.environ["PATH"], "TERM": "xterm-256color", "LANG": "en_US.UTF-8"},
            cwd=root,
        )
        env = dict(item.split("=", 1) for item in os.fsdecode(environment).split("\0") if item)
        env["AOC_REDUCED_MOTION"] = "1"
        yield root, env
    finally:
        shutil.rmtree(root)


class Terminal:
    def __init__(self, screen_class, stream_class, size, cwd, env, command):
        self.cols, self.rows = size
        self.screen = screen_class(*size)
        self.stream = stream_class(self.screen)
        self.frame = {}
        self.last_change = time.monotonic()
        self.pid, self.fd = pty.fork()
        if not self.pid:
            try:
                fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", self.rows, self.cols, 0, 0))
                os.chdir(cwd)
                os.execve(command[0], command, env)
            except OSError as error:
                os.write(2, f"capture PTY: {error}\n".encode())
                os._exit(127)
        self.screen.write_process_input = lambda data: self.send(data.encode())

    def __enter__(self):
        return self

    def __exit__(self, *_):
        try:
            self.send(b"\x03")
            deadline = time.monotonic() + 2
            while time.monotonic() < deadline and self.read(0.1):
                pass
        except OSError:
            pass
        finally:
            os.close(self.fd)
            if os.waitpid(self.pid, os.WNOHANG)[0] == 0:
                try:
                    os.killpg(self.pid, signal.SIGKILL)
                except (ProcessLookupError, PermissionError):  # macOS: EPERM on a zombie group
                    pass
                os.waitpid(self.pid, 0)

    def send(self, data):
        while data:
            data = data[os.write(self.fd, data):]
        self.last_change = time.monotonic()

    def read(self, timeout):
        if not select.select([self.fd], [], [], timeout)[0]:
            return True
        try:
            data = os.read(self.fd, 65536)
        except OSError as error:
            if error.errno == errno.EIO:  # Linux signals PTY EOF with EIO.
                return False
            raise
        if not data:
            return False
        self.stream.feed(data)
        # Active watches can emit cursor controls even when no cells change.
        for row in self.screen.dirty:
            line = self.screen.buffer[row]
            cells = tuple(line[col] for col in range(self.cols))
            if self.frame.get(row) != cells:
                self.frame[row] = cells
                self.last_change = time.monotonic()
        self.screen.dirty.clear()
        return True

    def text(self):
        return "\n".join(line.rstrip() for line in self.screen.display)

    def wait(self, pattern=None):
        deadline = time.monotonic() + TIMEOUT
        while time.monotonic() < deadline:
            if not self.read(QUIET):
                raise RuntimeError(f"TUI exited while waiting for {pattern!r}\n{self.text()}")
            if time.monotonic() - self.last_change >= QUIET:
                if pattern is None or re.search(pattern, self.text()):
                    return
        raise RuntimeError(f"Timed out waiting for {pattern!r}\n{self.text()}")

    def keys(self, names):
        for name in names.split():
            self.send(KEYS.get(name, name.encode()))
            self.wait()

    def edition(self, wanted):
        screen = self.text()
        match = re.search(r"\b(20\d\d)\s*/\s*Day\b", screen)
        now = datetime.now(timezone.utc)
        # AoC season begins at midnight US Eastern (05:00 UTC) on December 1.
        last_edition = now.year - (now < datetime(now.year, 12, 1, 5, tzinfo=timezone.utc))
        current = int(match[1]) if match else last_edition
        direction = "Left" if wanted < current else "Right"
        if current != wanted:
            self.send(KEYS[direction] * abs(current - wanted))
        self.wait(rf"\b{wanted}\b")

    def day(self, wanted):
        screen = self.text()
        match = re.search(r"\d{4}\s*/\s*Day\s+(\d\d)|[›>]\s*(\d\d)\b", screen)
        if match:
            current = int(match[1] or match[2])
            direction = "Up" if wanted < current else "Down"
            if current != wanted:
                self.send(KEYS[direction] * abs(current - wanted))
        else:
            self.send(KEYS["Up"] * 24 + KEYS["Down"] * (wanted - 1))
        self.wait(rf"(?:Day\s+|[›>]\s*){wanted:02d}\b")

    def click(self, cell):
        if isinstance(cell, str):
            target = next(((row.index(cell) + 1, y + 1) for y, row in
                           enumerate(self.screen.display[:3]) if cell in row), None)
            if target is None:
                raise RuntimeError(f"Tab {cell!r} missing from header\n{self.text()}")
            cell = target
        x, y = cell
        if not (1 <= x <= self.cols and 1 <= y <= self.rows):
            raise ValueError(f"mouse cell outside screen: {cell}")
        self.send(f"\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m".encode())
        self.wait()


def edit_fixture(project, edit, day1, day2):
    if edit == "watch-output":
        needle = "    fn task1(&self) -> String {"
        assert needle in day1
        source = day1.replace(needle, needle + '\n        println!("demo: counting lanterns");'
                              '\n        std::thread::sleep(std::time::Duration::from_secs(8));')
        (project / "src/2024/day1.rs").write_text(source)
        return
    needle = 'panic!("demo: kite knots are not handled yet")'
    assert needle in day2
    source = {
        "working-part-two": day2.replace(needle, '"knots".to_owned()'),
        "restore-day-two": day2,
        "compile-error": day2 + '\ncompile_error!("demo: invalid solver edit");\n',
    }[edit]
    (project / "src/2024/day2.rs").write_text(source)


ANSI = dict(zip(
    "black red green brown blue magenta cyan white brightblack brightred brightgreen "
    "brightbrown brightblue brightmagenta brightcyan brightwhite".split(),
    "45475a f38ba8 a6e3a1 f9e2af 89b4fa f5c2e7 94e2d5 bac2de 585b70 f38ba8 "
    "a6e3a1 f9e2af 89b4fa f5c2e7 94e2d5 a6adc8".split(),
))
# pyte 0.8 has a typo in the bright magenta background name.
ANSI["bfightmagenta"] = ANSI["brightmagenta"]


def render(screen, output):
    from PIL import Image, ImageDraw, ImageFont

    def load_font(candidate, size):
        try:
            return ImageFont.truetype(str(candidate), size)
        except OSError:
            return None

    def font(weight, dejavu):
        for candidate in (Path.home() / "Library/Fonts" / f"JetBrainsMonoNLNerdFont-{weight}.ttf",
                          f"DejaVuSansMono{dejavu}.ttf", "Menlo.ttc"):
            loaded = load_font(candidate, 15)
            if loaded:
                return loaded
        return ImageFont.load_default(size=15)

    def color(value, default):
        return "#" + (default if value == "default" else ANSI.get(value, value))

    normal, bold = font("Medium", ""), font("Bold", "-Bold")
    width, height, padding = round(normal.getlength("M")), 18, 8
    # Per-glyph fallback chain when the primary font lacks a symbol; a box is drawn last.
    symbols = [loaded for name in ("Menlo.ttc", "Apple Symbols.ttf", "Arial Unicode.ttf",
                                   "STIXGeneral.otf", "DejaVuSansMono.ttf")
               if (loaded := load_font(name, 15))]
    emoji = (load_font("Apple Color Emoji.ttc", 20)
             or load_font("NotoColorEmoji.ttf", 109))

    @lru_cache
    def missing(font, char):
        return bytes(font.getmask(char)) == bytes(font.getmask("\U0010ffff"))

    @lru_cache
    def glyph(char, heavy):
        primary = bold if heavy else normal
        return next((font for font in (primary, *symbols) if not missing(font, char)), None)

    @lru_cache
    def emoji_tile(char):
        if emoji is None or missing(emoji, char):
            return None
        left, top, right, bottom = emoji.getbbox(char)
        tile = Image.new("RGBA", (right - left, bottom - top))
        ImageDraw.Draw(tile).text((-left, -top), char, font=emoji, embedded_color=True)
        tile.thumbnail((2 * width, height - 2), Image.Resampling.LANCZOS)
        return tile
    image = Image.new("RGB", (screen.columns * width + 2 * padding,
                              screen.lines * height + 2 * padding), "#131318")
    draw = ImageDraw.Draw(image)
    for row in range(screen.lines):
        y = padding + row * height
        for col in range(screen.columns):
            x = padding + col * width
            cell = screen.buffer[row][col]
            fg, bg = color(cell.fg, "cdd6f4"), color(cell.bg, "121a23")
            if cell.reverse:
                fg, bg = bg, fg
            draw.rectangle((x, y, x + width - 1, y + height - 1), fill=bg)
    for row in range(screen.lines):
        y = padding + row * height
        for col in range(screen.columns):
            cell = screen.buffer[row][col]
            if not cell.data.strip():
                continue
            x = padding + col * width
            fg = color(cell.bg, "121a23") if cell.reverse else color(cell.fg, "cdd6f4")
            face = glyph(cell.data, cell.bold)
            tile = emoji_tile(cell.data) if face is None else None
            if tile is not None:
                image.paste(tile, (x + (2 * width - tile.width) // 2, y + 1), tile)
            elif face is None:
                draw.rectangle((x + 1, y + 3, x + width - 2, y + 15), outline=fg)
            else:
                draw.text((x, y + 14), cell.data, anchor="ls", fill=fg, font=face)
            if cell.underscore:
                draw.line((x, y + 16, x + width - 1, y + 16), fill=fg)
    output.parent.mkdir(parents=True, exist_ok=True)
    image.save(output, optimize=True)


def capture(root, env, name, size, output, dump_text, screen_class, stream_class):
    mode, steps = SCENARIOS[name]
    project = root / "aoc-demo"
    cwd = project if mode == "project" else root / "first-launch"
    cwd.mkdir(exist_ok=True)
    command = [str(root / "bin/aoc"), "tui"]
    if mode == "demo":
        command.append("--demo")
    day1 = (project / "src/2024/day1.rs").read_text()
    day2 = (project / "src/2024/day2.rs").read_text()
    with Terminal(screen_class, stream_class, size, cwd, env, command) as term:
        for step, value in steps:
            match step:
                case "keys":
                    term.keys(value)
                case "text":
                    term.send(value.encode())
                    term.wait()
                case "click":
                    term.click(value)
                case "wait":
                    term.wait(value)
                case "edition":
                    term.edition(value)
                case "day":
                    term.day(value)
                case "edit":
                    edit_fixture(project, value, day1, day2)
                case "snapshot":
                    path = output.with_name(f"{value}-{size[0]}x{size[1]}.png") if value else output
                    screen_text = term.text()
                    if str(Path.home()) in screen_text:
                        raise RuntimeError("Refusing to capture a screen containing your home path")
                    render(term.screen, path)
                    print(path, file=sys.stderr)
                    if dump_text:
                        print(f"\n--- {path.name} ---\n{screen_text}", flush=True)
                case _:
                    raise ValueError(f"unknown scenario step: {step}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--list", action="store_true", help="list scenario names")
    parser.add_argument("--binary", type=Path, help="path to the built aoc binary")
    parser.add_argument("--setup", type=Path, default=SETUP, help="setup.sh matching the binary")
    parser.add_argument("--size", type=terminal_size, action="append", metavar="COLSxROWS")
    parser.add_argument("--scenario", choices=SCENARIOS, action="append")
    parser.add_argument("--all", action="store_true", help="every scenario at the four review sizes")
    destination = parser.add_mutually_exclusive_group()
    destination.add_argument("--out", type=Path, help="primary PNG path for one scenario and size")
    destination.add_argument("--out-dir", type=Path, help="directory for a batch of PNGs")
    parser.add_argument("--dump-text", action="store_true", help="print each captured screen")
    args = parser.parse_args()
    if args.list:
        print("\n".join(SCENARIOS))
        return
    if args.all:
        args.scenario = args.scenario or list(SCENARIOS)
        args.size = args.size or list(REVIEW_SIZES)
    if not args.binary or not args.scenario or not (args.out or args.out_dir):
        parser.error("--binary, --scenario and either --out or --out-dir are required")
    try:
        import pyte
        import PIL  # Verify dependencies before setting up the sandbox.
    except ImportError as error:
        parser.exit(1, f"{error}. Install dependencies with python3 -m pip install --user pyte Pillow\n")
    sizes = args.size or [(100, 30)]
    if args.out and len(sizes) * len(args.scenario) != 1:
        parser.error("use --out-dir for multiple sizes or scenarios")

    try:
        with sandbox(args.setup.resolve(), args.binary.resolve()) as (root, env):
            # Keep the Cargo target and path dependency warm while resetting all
            # project data between captures, including registry and benchmark files.
            for name in ("aoc-demo", "cache"):
                shutil.copytree(root / name, root / "seed" / name)
            for name in args.scenario:
                for size in sizes:
                    output = args.out or args.out_dir / f"{name}-{size[0]}x{size[1]}.png"
                    capture(root, env, name, size, output, args.dump_text, pyte.Screen, pyte.ByteStream)
                    for tree in ("aoc-demo", "cache", "first-launch"):
                        if (root / tree).exists():
                            shutil.rmtree(root / tree)
                    for tree in ("aoc-demo", "cache"):
                        shutil.copytree(root / "seed" / tree, root / tree)
    except (OSError, RuntimeError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"capture: {error}\n")


if __name__ == "__main__":
    main()
