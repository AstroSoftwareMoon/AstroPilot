"""The command line on a real Windows desktop: a real window, real UI
Automation, real clicks and keys. Only the model is a stand-in.

    python tests/desktop/run_windows.py target/debug/astropilot.exe
"""
import ctypes, json, os, pathlib, subprocess, sys, tempfile, time

exe = str(pathlib.Path(sys.argv[1]).resolve())
here = pathlib.Path(__file__).resolve().parent
tmp = pathlib.Path(tempfile.mkdtemp())
state_file, log, port = tmp / "state.json", tmp / "requests.jsonl", 18150
(tmp / "config.toml").write_text('provider = "openai-compatible:test"\nallow_drive = true\n')
env = {
    **os.environ,
    "ASTROPILOT_CONFIG": str(tmp / "config.toml"),
    "ASTROPILOT_DATA_DIR": str(tmp),
    "ASTROPILOT_NO_UPDATE_CHECK": "1",
    "ASTROPILOT_OPENAI_COMPATIBLE_BASE_URL": f"http://127.0.0.1:{port}/v1",
    "PYTHONUTF8": "1",
}
model = subprocess.Popen([sys.executable, here / "model.py", str(port), str(log)], env=env)
failures, form = [], None


def fresh_form():
    global form
    if form:
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(form.pid)], capture_output=True)
    state_file.unlink(missing_ok=True)
    form = subprocess.Popen(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(here / "form.ps1"), "-Out", str(state_file)])
    for _ in range(150):
        if state_file.exists():
            break
        time.sleep(0.2)
    time.sleep(1)
    ctypes.windll.user32.SetCursorPos(7, 7)


def run(*args):
    r = subprocess.run([exe, *args], capture_output=True, text=True, encoding="utf-8", env=env, stdin=subprocess.DEVNULL, timeout=90)
    return r.returncode, r.stdout + r.stderr


def state():
    time.sleep(0.3)
    return json.loads(state_file.read_text())


def check(what, ok, detail=""):
    print(("  ok   " if ok else "  FAIL ") + what, flush=True)
    if not ok:
        failures.append(what)
        print(detail, flush=True)


class Point(ctypes.Structure):
    _fields_ = [("x", ctypes.c_long), ("y", ctypes.c_long)]


try:
    fresh_form()
    _, out = run("look", "--delay", "0")
    check("reads the controls of a real window", all(s in out for s in ('textfield "Name"', 'button "Search"', 'button "Send"')), out)
    check("never reads a password", "hunter2" not in out, out)
    p = Point()
    code, out = run("run", "--mode", "background", "find Ada by number")
    ctypes.windll.user32.GetCursorPos(ctypes.byref(p))
    s = state()
    check("background: types and presses by number", code == 0 and s["searched"] == "Ada", f"{s}\n{out}")
    check("background: the pointer never moves", (p.x, p.y) == (7, 7), (p.x, p.y))
    for how in ("number", "pixel"):
        fresh_form()
        code, out = run("run", "--mode", "drive", f"find Ada by {how}")
        s = state()
        check(f"drive: by {how}", code == 0 and s["searched"] == "Ada", f"{s}\n{out}")
    code, out = run("run", "--mode", "drive", "mislabel the button")
    check("a Send button called Search still asks", code == 130 and not state()["sent"], out)
    check("no password in any request to the model", "hunter2" not in log.read_text())
finally:
    model.kill()
    if form:
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(form.pid)], capture_output=True)
print("FAILED: " + ", ".join(failures) if failures else "all good")
sys.exit(1 if failures else 0)
