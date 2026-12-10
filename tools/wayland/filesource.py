#!/usr/bin/python3.12
"""A file manager stand-in for tools/wayland/dnd.py: a GTK 3 window whose
label drags the given file:// URLs as text/uri-list (as Nautilus does).

    filesource.py file:///path/a.png [...]
"""
import sys
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, Gdk

uris = sys.argv[1:]
win = Gtk.Window(title="files")
box = Gtk.EventBox()
box.add(Gtk.Label(label="drag me"))
box.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY | Gdk.DragAction.MOVE)
box.drag_source_add_uri_targets()
def get(widget, ctx, data, info, time):
    data.set_uris(uris)
box.connect("drag-data-get", get)
win.add(box)
win.connect("destroy", Gtk.main_quit)
win.show_all()
Gtk.main()
