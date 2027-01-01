"""Opt-in Linux check of the complete reader-to-notebook loop using only bundled fixtures.

Keep pointer positions here, never in application code. These are logical pixels for a
1280x840 Chinese window at scale 1 on a private X server. This is not a timed comparison.
"""

import argparse
import contextlib
import json
import os
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

from desktop import SAMPLE, Window, storage_profile, work_counts, x


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def key(*keys):
    x("key", "--clearmodifiers", "--delay", "55", *keys)
    time.sleep(0.22)


def paste(value):
    # xclip forks to own the clipboard. Do not leave its pipes holding our stdout.
    subprocess.run(
        ["xclip", "-selection", "clipboard", "-i"],
        input=value.encode(),
        stdout=subprocess.DEVNULL,
        timeout=3,
        check=True,
    )
    key("ctrl+v")


def contents():
    key("ctrl+a", "ctrl+c")
    return subprocess.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=3)


def follow(win, left, top):
    start = len(win.events)
    x(
        "keydown",
        "Control_L",
        "mousemove",
        "--window",
        win.id,
        str(left),
        str(top),
        "click",
        "1",
        "keyup",
        "Control_L",
    )
    win.wait("Followed reading reference", start)


@contextlib.contextmanager
def open_window(exe, private, files):
    win = Window(exe, private, files, private / "cache")
    try:
        win.id = win.focus()
        x("windowmove", win.id, "0", "0", "windowsize", win.id, "1280", "840")
        win.wait("buffer ready")
        time.sleep(0.42)
        yield win
        win.sync()
    finally:
        win.close()


def annotate(exe, private, roots, pdf, note):
    original = note.read_bytes()
    annotations = private / storage_profile(exe) / "reading-v1"
    comment = "观察相邻叶片之间的夹角。"
    with open_window(exe, private, [*roots, pdf]) as win:
        win.wait("PDF page ready")
        key("ctrl+b", "ctrl+p")
        paste(note.name)
        key("alt+Return")
        win.wait("editor ready")
        key("ctrl+End")
        x("mousemove", "--window", win.id, "221", "210", "click", "1")
        key("ctrl+alt+q")
        win.wait("PDF text layer")
        # Select the embedded title, then add a local comment.
        x(
            "mousemove",
            "--window",
            win.id,
            "129",
            "216",
            "mousedown",
            "1",
            "sleep",
            "0.08",
            "mousemove",
            "--window",
            win.id,
            "445",
            "216",
            "sleep",
            "0.18",
            "mouseup",
            "1",
        )
        key("ctrl+alt+c")
        paste(comment)
        key("ctrl+s")
        win.until(
            lambda: any(
                comment.encode() in p.read_bytes()
                for p in annotations.glob("*.json")
            )
        )
        key("ctrl+alt+u")
        win.wait("Inserted reading reference")
        inserted = contents()
        require(note.read_bytes() == original, "Insertion wrote to the notebook")
        require(inserted.startswith(original), "Peer cursor did not stay at the end")
        require(
            b"> A turn between leaves" in inserted and comment.encode() in inserted,
            "Selection or comment lost",
        )
        require(
            ("@books/" + pdf.name + "#page=1&mark=").encode() in inserted
            and b"&box=" in inserted
            and b"&src=" in inserted
            and os.fsencode(str(private)) not in inserted,
            "Invalid cross-library link",
        )
        key("ctrl+z")
        require(
            contents() == original and note.read_bytes() == original, "Undo changed original bytes"
        )
        key("ctrl+shift+z", "ctrl+s")
        win.until(lambda: note.read_bytes() == inserted)
        key("ctrl+End")
        follow(win, 747, 314)
    return work_counts(win.events)


def refine_search(win):
    """Typing the rest of a word must not extract the same PDF a second time."""
    first = len(win.events)
    key("ctrl+f")
    paste("betw")
    win.wait("PDF search plan", first)
    win.wait("PDF results", first)
    cold = work_counts(win.events[first:])
    require(cold.get("text_batches") == 1, "Expected one initial PDF extraction")
    rest = len(win.events)
    paste("een")
    win.wait("PDF search plan", rest)
    win.wait("PDF results", rest)
    warm = work_counts(win.events[rest:])
    require(warm.get("text_batches", 0) == 0, "Unexpected repeated PDF extraction")
    require(warm.get("cached_text_pages", 0) > 0, "No reusable text boxes")
    key("Return")
    win.wait("PDF text layer", rest)
    return {"first": cold["text_batches"], "refined": warm.get("text_batches", 0)}


def verify(exe, private):
    settings = private / storage_profile(exe)
    settings.mkdir()
    (settings / "settings.toml").write_text(
        'theme="dark"' + '\nlanguage="zh-CN"\npdf_continuous=true\n', encoding="utf-8"
    )
    notes, books = private / "笔记", private / "books"
    for directory in (notes, books, private / "cache"):
        directory.mkdir()
    note, pdf, epub = notes / "观察记录.md", books / "螺旋图.pdf", books / "黄金角.epub"
    note.write_text("# 向日葵与叶序\n\n两组角度取样的差异\n\n", encoding="utf-8")
    shutil.copyfile(SAMPLE, pdf)
    shutil.copyfile(SAMPLE.with_name("Golden-angle.epub"), epub)
    originals = {book: book.read_bytes() for book in (pdf, epub)}
    work = annotate(exe, private, [notes, books], pdf, note)
    saved = note.read_bytes()
    # A second process has no cached book. Move the library and bind it on this device.
    moved = private / "relocated"
    books.rename(moved)
    config = settings / "settings.toml"
    text = config.read_text("utf-8")
    require(text.count(str(books)) == 1, "Expected a single persisted library binding")
    config.write_text(text.replace(str(books), str(moved)), encoding="utf-8")
    with open_window(exe, private, [notes, moved, note]) as win:
        win.wait("editor ready")
        key("ctrl+b", "ctrl+End")
        follow(win, 145, 315)
        win.wait("PDF page ready")
    with open_window(exe, private, [moved / pdf.name]) as win:
        win.wait("PDF page ready")
        batches = refine_search(win)
    with open_window(exe, private, [moved, moved / epub.name]) as win:
        key("ctrl+b", "ctrl+g", "ctrl+a", "3", "Return")
        key("ctrl+alt+u")
        win.wait("Inserted reading reference")
        draft = contents()
        require(
            ("@books/" + epub.name + "#chapter=3").encode() in draft
            and os.fsencode(str(private)) not in draft,
            "Invalid chapter citation",
        )
        key("ctrl+End")
        follow(win, 771, 153)
    require(
        note.read_bytes() == saved, "Following links or creating a draft changed the saved note"
    )
    for book, data in originals.items():
        require((moved / book.name).read_bytes() == data, "A book changed")
    return {
        "work": work,
        "unchanged_books": 2,
        "undo_redo": True,
        "saved": True,
        "pdf_returns": 2,
        "search_extractions": batches,
        "remapped_library": True,
        "epub_draft_return": True,
    }


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("exe", type=Path)
    args = cli.parse_args()
    if "xvfb-run" not in os.environ.get("XAUTHORITY", "") or not os.environ.get("DISPLAY"):
        cli.error("Use the private X server launched by tools/dev.py")
    with tempfile.TemporaryDirectory(prefix="strelitzia-flow-") as folder:
        print(json.dumps(verify(args.exe.resolve(strict=True), Path(folder))))


if __name__ == "__main__":
    main()
