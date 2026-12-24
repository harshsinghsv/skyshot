# A harmless window for the end-to-end check to operate, on Linux.
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

w = Gtk.Window(title="SkyShot Test Target")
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

w.show_all()
w.present()
Gtk.main()
