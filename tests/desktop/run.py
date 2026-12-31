#!/usr/bin/python3
"""End to end on a real desktop: a real window and window manager, real clicks
and keys, the real accessibility tree. Nothing simulated but the model.

    tests/desktop/run.py [--scale 2] [--bin target/debug/astropilot]
    tests/desktop/run.py --app target/debug/astropilot-app [--shots DIR]

Needs: xvfb openbox xdotool x11-xserver-utils at-spi2-core python3-gi gir1.2-gtk-3.0 dbus
"""
import argparse, json, math, os, pathlib, shutil, subprocess, sys, tempfile, time

ap = argparse.ArgumentParser()
ap.add_argument("--scale", type=int, default=1)
ap.add_argument("--bin", default="target/debug/astropilot")
ap.add_argument("--app", help="test the desktop app instead of the command line")
ap.add_argument("--shots", help="keep screenshots of the app at work here")
ap.add_argument("--repeat", type=int, default=2, help="how many times to talk to the app")
ap.add_argument("--no-compositor", action="store_true")
ap.add_argument("--lang", default="en")
ap.add_argument("--inside", action="store_true")
a = ap.parse_args()
here = pathlib.Path(__file__).resolve().parent
if not a.inside:
    # Its own display and its own session bus, so runs do not disturb each other.
    size = f"{1280 * a.scale}x{800 * a.scale}x24"
    env = {k: v for k, v in os.environ.items() if k not in ("WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS")}
    sys.exit(subprocess.call(["xvfb-run", "-a", "-s", f"-screen 0 {size} -dpi {96 * a.scale}", "dbus-run-session", "--", sys.executable, __file__, "--inside", "--scale", str(a.scale), "--bin", a.bin, "--repeat", str(a.repeat), "--lang", a.lang, *(["--no-compositor"] if a.no_compositor else []), *(["--app", a.app] if a.app else []), *(["--shots", a.shots] if a.shots else [])], env=env))

tmp = pathlib.Path(tempfile.mkdtemp(prefix="astropilot-e2e-"))
state_file, log = tmp / "state.json", tmp / "requests.jsonl"
port = 18100 + os.getpid() % 5000
env = {
    **os.environ,
    "GDK_SCALE": str(a.scale),
    "ASTROPILOT_CONFIG": str(tmp / "config.toml"),
    "ASTROPILOT_DATA_DIR": str(tmp),
    "ASTROPILOT_NO_UPDATE_CHECK": "1",
    "ASTROPILOT_OPENAI_COMPATIBLE_BASE_URL": f"http://127.0.0.1:{port}/v1",
}
(tmp / "config.toml").write_text('provider = "openai-compatible:test"\nallow_drive = true\n')
subprocess.run(["xrdb", "-merge"], input=f"Xft.dpi: {96 * a.scale}\n", text=True, check=False)
procs = [subprocess.Popen(["openbox"], stderr=subprocess.DEVNULL), subprocess.Popen([sys.executable, here / "model.py", str(port), log])]
failures = []


def sh(*c):
    return subprocess.run(c, capture_output=True, text=True, env=env).stdout.strip()


def fresh_form(*extra):
    global form
    if "form" in globals():
        form.kill()
        form.wait()
    state_file.unlink(missing_ok=True)
    form = subprocess.Popen([sys.executable, here / "form.py", state_file, *extra], env=env, stderr=subprocess.DEVNULL)
    for _ in range(100):
        if state_file.exists() and "Directory" in sh("xdotool", "getactivewindow", "getwindowname"):
            break
        time.sleep(0.1)
    time.sleep(0.4)
    sh("xdotool", "mousemove", "7", "7")


def run(*args):
    r = subprocess.run([a.bin, *args], capture_output=True, text=True, env=env, stdin=subprocess.DEVNULL, timeout=60)
    return r.returncode, r.stdout + r.stderr


def state():
    time.sleep(0.2)
    return json.loads(state_file.read_text())


def check(what, ok, detail=""):
    print(("  ok   " if ok else "  FAIL ") + what)
    if not ok:
        failures.append(what)
        print(detail)


def shot(name):
    if a.shots:
        subprocess.run(["import", "-window", "root", f"{a.shots}/{name}.png"])


def window(title, tries=60):
    for _ in range(tries):
        w = sh("xdotool", "search", "--onlyvisible", "--name", f"^{title}$").split()
        if w:
            return w[0]
        time.sleep(0.25)
    return None


def test_app():
    (tmp / "app.json").write_text('{"onboarded": true}')
    (tmp / "config.toml").write_text('provider = "openai-compatible:test"\nallow_drive = true\nmode = "drive"\nlang = "' + a.lang + '"\ncheck_updates = false\nstt = "local:"\n')
    # A microphone that plays a tone: ALSA reads the "recording" from a file.
    tone = tmp / "tone.raw"
    tone.write_bytes(b"".join(int(12000 * math.sin(i / 48000 * 440 * math.tau)).to_bytes(2, "little", signed=True) for i in range(48000)) * 30)
    asound = tmp / "asound.conf"
    asound.write_text(
        'pcm.!default { type plug slave.pcm tone }\n'
        f'pcm.tone {{ type file slave.pcm silent file /dev/null infile "{tone}" format raw }}\n'
        'pcm.silent { type null }\n'
        'pcm.tone_hw { type null }\nctl.!default { type null }\n'
    )
    env.update(ALSA_CONFIG_PATH=f"/usr/share/alsa/alsa.conf:{asound}", ASTROPILOT_WHISPER_BASE_URL=f"http://127.0.0.1:{port}/v1")
    if shutil.which("picom") and not a.no_compositor:
        procs.append(subprocess.Popen(["picom", "--backend", "xrender"], stderr=subprocess.DEVNULL, stdout=subprocess.DEVNULL))
    if a.shots and os.environ.get("WALLPAPER"):
        sh("feh", "--no-fehbg", "--bg-fill", os.environ["WALLPAPER"])
    es = a.lang == "es"
    fresh_form()
    procs.append(subprocess.Popen([a.app], env=env, stderr=subprocess.DEVNULL))
    main = window("AstroPilot")
    check("the app opens", main is not None)
    time.sleep(3)

    def ask(text):
        """Type in the app's own window, like a person would."""
        sh("xdotool", "windowactivate", "--sync", main)
        time.sleep(0.8)
        sh("xdotool", "type", "--delay", "15", text)
        sh("xdotool", "key", "Return")

    ask("busca a Ada" if es else "find Ada")
    time.sleep(1.2)
    shot("app-working")
    if a.no_compositor:
        check("no black sheet over the screen without a compositor", window("AstroPilot overlay", 1) is None)
    for _ in range(40):
        if state()["searched"] is not None:
            break
        time.sleep(0.2)
    check("the app gets out of the way and works in your window", state()["searched"] == "Ada", state())
    time.sleep(2.5)
    last = sorted((tmp / "runs").glob("*.jsonl"), key=lambda f: f.stat().st_mtime)[-1].read_text()
    check("and it ends well", '"outcome":"Done"' in last, last)
    check("its own window is hidden meanwhile", window("AstroPilot", 1) is None)
    check("the pill shows what happens", window("AstroPilot pill", 4) is not None)
    shot("app-finished")

    # A tap on the shortcut brings the window back.
    sh("xdotool", "key", "ctrl+shift+space")
    check("a tap on the shortcut opens the window", window("AstroPilot", 12) is not None)
    time.sleep(0.8)
    ask("dile que voy" if es else "tell her I am in")
    pill = window("AstroPilot pill", 20)
    # The question is there when the pill shows its amber countdown.
    amber = 0
    for _ in range(40):
        time.sleep(0.25)
        colours = subprocess.run(["import", "-window", pill, "-fill", "white", "-fuzz", "8%", "-opaque", "#ffb020", "-fill", "black", "+opaque", "white", "-format", "%[fx:mean*w*h]", "info:"], capture_output=True, text=True, env=env).stdout
        amber = float(colours or 0)
        if state()["sent"] or amber > 20:
            break
    time.sleep(0.4)
    shot("app-asks")
    check("nothing is sent before the answer", not state()["sent"])
    geo = dict(l.split("=") for l in sh("xdotool", "getwindowgeometry", "--shell", pill).splitlines() if "=" in l)
    x, y = int(geo["X"]) + int(geo["WIDTH"]) - 75 * a.scale, int(geo["Y"]) + int(geo["HEIGHT"]) // 2
    # Moving to the button is an answer, not taking over.
    for i in range(1, 11):
        sh("xdotool", "mousemove", str(x * i // 10), str(y * i // 10))
    sh("xdotool", "click", "1")
    for _ in range(25):
        if state()["sent"]:
            break
        time.sleep(0.2)
    check("Allow on the pill sends it", state()["sent"], state())

    # Hold the shortcut and talk, without ever leaving the other app. More
    # than once: a click lost now and then is still a lost click.
    good = 0
    for i in range(a.repeat):
        time.sleep(1 + 1.7 * (i % 4))
        fresh_form()
        sh("xdotool", "keydown", "ctrl", "keydown", "shift", "keydown", "space")
        time.sleep(1.3)
        shot("app-listens")
        sh("xdotool", "keyup", "space", "keyup", "shift", "keyup", "ctrl")
        for _ in range(40):
            if state()["searched"] is not None:
                break
        good += state()["searched"] == "Ada"
    check(f"hold the shortcut, talk, and it is done ({good} of {a.repeat})", good == a.repeat, state())


try:
    time.sleep(1)
    print(f"scale {a.scale}" + (" (app)" if a.app else ""))
    if a.app:
        test_app()
        raise SystemExit
    fresh_form()
    _, out = run("look", "--delay", "0")
    check("reads the controls of a real window", all(s in out for s in ('textfield "Name"', 'button "Search"', 'button "Send"', 'textfield "Password"')), out)
    check("never reads a password", "hunter2" not in out, out)

    code, out = run("run", "--mode", "background", "find Ada by number")
    s = state()
    check("background: types and presses by number", code == 0 and s["searched"] == "Ada" and s["clicks"] == 1, f"{s}\n{out}")
    check("background: the pointer never moves", "x:7 y:7" in sh("xdotool", "getmouselocation"), sh("xdotool", "getmouselocation"))

    fresh_form()
    code, out = run("run", "--mode", "drive", "find Ada by number")
    s = state()
    check("drive: real clicks land on the control", code == 0 and s["searched"] == "Ada", f"{s}\n{out}")

    fresh_form("--cover")
    time.sleep(1)
    code, out = run("run", "--mode", "drive", "find Ada by number")
    s = state()
    check("drive: a covered button is pressed, not what covers it", code == 0 and s["searched"] == "Ada" and "cover" not in s, f"{s}\n{out}")

    fresh_form()
    code, out = run("run", "--mode", "drive", "find Ada by pixel")
    s = state()
    check("drive: screenshot pixels map to the screen", code == 0 and s["searched"] == "Ada", f"{s}\n{out}")

    code, out = run("run", "--mode", "drive", "write an essay")
    essay = "Año nuevo, ¿qué tal, Núñez? 100 €. " * 20
    for _ in range(20):  # a busy app shows the last letters a moment later
        if state()["query"] == essay:
            break
    check("types a long text, every letter, and is not taken for the user", code == 0 and state()["query"] == essay, f"{len(state()['query'])}\n{out[-400:]}")

    code, out = run("run", "--mode", "drive", "mislabel the button")
    check("a Send button called Search still asks (and no answer is no)", code == 130 and "sends a message" in out and not state()["sent"], out)

    fresh_form()
    run("routines", "add", "find ada", "--line", 'type [textfield "Name"] "Ada"', "--line", 'press [button "Search"]')
    sh("xdotool", "getactivewindow", "windowmove", str(500 * a.scale), str(400 * a.scale))
    time.sleep(0.5)
    before = len(log.read_text().splitlines())
    code, out = run("run", "--mode", "drive", "find ada")
    s = state()
    check("a routine works after the window moved, with no model", code == 0 and s["searched"] == "Ada" and len(log.read_text().splitlines()) == before, f"{s}\n{out}")

    fresh_form()
    for what, poke in (("Esc twice stops it", ("key", "--delay", "120", "Escape", "Escape")), ("moving the mouse takes over", ("mousemove", "300", "300"))):
        p = subprocess.Popen([a.bin, "run", "--mode", "drive", "keep waiting"], env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(2)
        running = p.poll() is None
        sh("xdotool", *poke)
        try:
            check(what, running and p.wait(3) == 130)
        except subprocess.TimeoutExpired:
            p.kill()
            check(what, False, "still running")
        sh("xdotool", "mousemove", "7", "7")

    code, out = run("run", "find Ada by number")
    check("dry-run touches nothing", code == 0 and state()["searched"] is None, out)
    check("no password in any request to the model", "hunter2" not in log.read_text())
except SystemExit:
    pass
finally:
    if failures and shutil.which("import"):
        subprocess.run(["import", "-window", "root", str(tmp / "failed.png")])
        print("screenshot:", tmp / "failed.png")
    for p in [*procs, globals().get("form")]:
        if p:
            p.kill()
print("FAILED: " + ", ".join(failures) if failures else "all good")
sys.exit(1 if failures else 0)
