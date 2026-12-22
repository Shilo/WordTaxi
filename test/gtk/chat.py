# A chat window made with GTK 4, like Gajim: Windows sees nothing in it but a picture.
# Writes what is in its text box, and whether it "sent" anything, to the file it is given.
import sys

import gi

gi.require_version("Gdk", "4.0")
gi.require_version("Gtk", "4.0")
gi.require_version("GtkSource", "5")
from gi.repository import Gdk, GLib, Gtk, GtkSource

log = open(sys.argv[1], "w", encoding="utf-8", newline="\n", buffering=1)
MESSAGES = ["jajaja no mames wey, esa pelea estuvo brutal", "oye ¿la repetimos mañana?"]


def activate(app):
    window = Gtk.ApplicationWindow(application=app, title="Gajim", default_width=700, default_height=500)
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
    labels = [Gtk.Label(label=m, selectable=True, xalign=0, margin_start=60) for m in MESSAGES]
    for label in labels:
        box.append(label)
    view = GtkSource.View(accepts_tab=False, wrap_mode=Gtk.WrapMode.WORD_CHAR, vexpand=True)
    text = view.get_buffer()
    text.connect("changed", lambda b: log.write("text " + b.get_text(*b.get_bounds(), True).replace("\n", "\\n") + "\n"))

    def key(_controller, value, _code, state):
        if value == Gdk.KEY_Return and not state & Gdk.ModifierType.SHIFT_MASK:
            log.write("sent\n")
            return True
        if value == Gdk.KEY_F2:  # selects the first message, as a double click would
            labels[0].grab_focus()
            labels[0].select_region(0, -1)
        return False

    keys = Gtk.EventControllerKey()
    keys.connect("key-pressed", key)
    view.add_controller(keys)
    box.append(view)
    window.set_child(box)
    window.present()
    view.grab_focus()
    GLib.idle_add(lambda: log.write("ready\n") and False)


app = Gtk.Application(application_id=None)
app.connect("activate", activate)
app.run([])
