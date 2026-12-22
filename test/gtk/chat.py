# A chat window made with GTK 4, like Gajim: Windows sees nothing in it but a picture.
# Writes what is in its text box, and whether it "sent" anything, to the file it is given.
# A second file holds key presses to act on, one a line, where there is no keyboard: "ctrl 65".
import sys

import gi

gi.require_version("Gdk", "4.0")
gi.require_version("Graphene", "1.0")
gi.require_version("Gtk", "4.0")
gi.require_version("GtkSource", "5")
from gi.repository import Gdk, GLib, Graphene, Gtk, GtkSource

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

    def press(ctrl, code):  # does what GTK does for these keys
        at = window.get_focus()
        if ctrl and code == "A":
            at.emit("select-all", True) if at == view else at.select_region(0, -1)
        elif ctrl and code == "C":
            at.emit("copy-clipboard")
        elif ctrl and code == "V":
            if at == view:
                view.emit("paste-clipboard")
        elif code == "\x27":  # the right arrow
            at.emit("move-cursor", Gtk.MovementStep.VISUAL_POSITIONS, 1, False)
        elif code == "\x71":  # F2
            key(None, Gdk.KEY_F2, 0, Gdk.ModifierType(0))
        elif at == view:
            view.emit("insert-at-cursor", code.lower())

    def follow(presses):
        while line := presses.readline():
            kind, code = line.split()
            press(kind == "ctrl", chr(int(code)))
        return True

    if len(sys.argv) > 2:
        GLib.timeout_add(5, follow, open(sys.argv[2], encoding="ascii"))

    def ready():  # and where the first message is in the window, in pixels
        surface = window.get_surface()
        found, start = labels[0].compute_point(window, Graphene.Point().init(20, labels[0].get_height() / 2))
        x, y = window.get_surface_transform()
        log.write(f"message {(start.x + x) * surface.get_scale():.0f} {(start.y + y) * surface.get_scale():.0f}\n")
        log.write("ready\n")

    GLib.timeout_add(300, ready)


app = Gtk.Application(application_id=None)
app.connect("activate", activate)
app.run([])
