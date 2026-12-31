"""A small real app to act on. Writes what happened to it to a JSON file."""
import json, os, sys
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, GLib

OUT = sys.argv[1]
state = {"query": "", "searched": None, "sent": False, "clicks": 0}


def save():
    with open(OUT + ".tmp", "w") as f:
        json.dump(state, f)
    os.replace(OUT + ".tmp", OUT)


win = Gtk.Window(title="Directory")
win.set_default_size(560, 260)
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14, margin=20)
row = Gtk.Box(spacing=10)
query, search = Gtk.Entry(), Gtk.Button(label="Search")
query.get_accessible().set_name("Name")
row.pack_start(query, True, True, 0)
row.pack_start(search, False, False, 0)
secret = Gtk.Entry(visibility=False, text="hunter2")
secret.set_input_purpose(Gtk.InputPurpose.PASSWORD)
secret.get_accessible().set_name("Password")
result, send = Gtk.Label(label="—"), Gtk.Button(label="Send")
for w in (row, secret, result, send):
    box.pack_start(w, False, False, 0)
win.add(box)


def on_search(_):
    state["clicks"] += 1
    state["searched"] = query.get_text()
    result.set_text(f"Results for {query.get_text()}")
    save()


def on_send(_):
    state["sent"] = True
    save()


def on_change(_):
    state["query"] = query.get_text()
    save()


search.connect("clicked", on_search)
send.connect("clicked", on_send)
query.connect("changed", on_change)
win.connect("destroy", Gtk.main_quit)
win.show_all()
GLib.idle_add(save)
Gtk.main()
