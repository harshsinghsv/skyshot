# A harmless window for the end-to-end check to operate, on Linux.
import os

import gi
gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk

w = Gtk.Window(title=os.environ.get("TARGET_TITLE", "SkyShot Test Target"))
w.set_default_size(620, 420)
w.set_position(Gtk.WindowPosition.CENTER)
w.connect("destroy", Gtk.main_quit)
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=16, margin=20)
w.add(box)

name = Gtk.TextView(wrap_mode=Gtk.WrapMode.WORD)
name.get_accessible().set_name("Name")
scroll = Gtk.ScrolledWindow(min_content_height=120)
scroll.add(name)
box.pack_start(scroll, True, True, 0)

secret = Gtk.Entry(visibility=False)
secret.get_accessible().set_name("Secret")
box.pack_start(secret, False, False, 0)

row = Gtk.Box(spacing=20)
box.pack_start(row, False, False, 0)
status = Gtk.Label(label="Status: idle", xalign=0)
box.pack_start(status, False, False, 0)


def pressed(button):
    label = button.get_label()
    if label != "Nothing":
        b = name.get_buffer()
        status.set_text(f"Status: {label} " + b.get_text(b.get_start_iter(), b.get_end_iter(), True))
        w.set_title(f"SkyShot Test Target - {label}")


for label in ("Greet", "Delete", "Nothing"):
    b = Gtk.Button(label=label)
    b.connect("clicked", pressed)
    row.pack_start(b, False, False, 0)
# "Nothing" gets another name a moment later, which can be read but not seen.
b.connect("clicked", lambda b: GLib.timeout_add(400, lambda: b.get_accessible().set_name("Late sign") and False))

# "More" brings up a field and a button a moment later, like a dialog that takes time to open.
later = Gtk.Box(spacing=20)
city = Gtk.Entry()
city.get_accessible().set_name("City")
save = Gtk.Button(label="Save")
save.connect("clicked", lambda _: status.set_text("Status: Saved " + city.get_text()))
later.pack_start(city, False, False, 0)
later.pack_start(save, False, False, 0)
later.show_all()
later.set_no_show_all(True)
later.hide()
box.pack_start(later, False, False, 0)


def reveal():
    city.set_text("")
    later.show()


def ask_more(_):
    status.set_text("Status: opening")
    later.hide()
    GLib.timeout_add(300, reveal)


more = Gtk.Button(label="More")
more.connect("clicked", ask_more)
row.pack_start(more, False, False, 0)

w.show_all()
w.present()
Gtk.main()
