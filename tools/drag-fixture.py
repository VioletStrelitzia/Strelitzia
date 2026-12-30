"""Serve a temporary file as a text/uri-list drag under the isolated X server."""
import os
import sys
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk

assert "xvfb-run" in os.environ["XAUTHORITY"]
file = Path(sys.argv[1]).resolve(strict=True)
assert file.is_relative_to(Path(__file__).resolve().parents[1] / "target/qa")
window = Gtk.Window(title="VioletDropSource")
window.set_default_size(156, 128)
source = Gtk.EventBox()
source.add(Gtk.Label(label="Drop sample"))
source.drag_source_set(
    Gdk.ModifierType.BUTTON1_MASK,
    [Gtk.TargetEntry.new("text/uri-list", 0, 0)],
    Gdk.DragAction.COPY,
)


def provide(_widget, _context, data, *_args):
    data.set_uris([file.as_uri()])
    print("offered", flush=True)


source.connect("drag-data-get", provide)
source.connect("drag-end", lambda *_: print("drag ended", flush=True))
window.add(source)
window.show_all()
print("ready", flush=True)
Gtk.main()
