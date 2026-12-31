"""A stand-in for a hosted model: an OpenAI-compatible server that decides only
from what AstroPilot sends it, and keeps every request for the checks."""
import json, re, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT, LOG = int(sys.argv[1]), sys.argv[2]


def plan(text):
    task = re.search(r"^Task: (.*)$", text, re.M).group(1)
    controls = {(m[2], m[3]): (m[1], int(m[4]), int(m[5])) for m in re.finditer(r'^#(\d+) (\w+) "([^"]*)" @(-?\d+),(-?\d+)', text, re.M)}
    if "waiting" in task:
        return "wait 9000\n"
    if "→ ok" in text:
        es = "Language: es" in text
        if "press [button \"Send\"]" in text:
            return 'done "Avisada."\n' if es else 'done "Told her."\n'
        return 'done "Aquí está Ada."\n' if es else 'done "Found her."\n'
    name, button, send = controls[("textfield", "Name")], controls[("button", "Search")], controls[("button", "Send")]
    if task in ("tell her I am in", "dile que voy"):
        return f"press #{send[0]}\n"
    if "by pixel" in task:
        return f'click {name[1]} {name[2]} "Name"\ntype "Ada"\nclick {button[1]} {button[2]} "Search"\n'
    if "essay" in task:
        return f'type #{name[0]} "{"Año nuevo, ¿qué tal, Núñez? 100 €. " * 20}"\n'
    if "mislabel" in task:
        return f'click {send[1]} {send[2]} "Search"\n'
    return f'type #{name[0]} "Ada"\npress #{button[0]}\n'


class H(BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers["content-length"]))
        if self.path.endswith("/audio/transcriptions"):
            # "Hears" the task when real sound arrives as a 16 kHz mono WAV.
            i = body.find(b"RIFF")
            rate, pcm = int.from_bytes(body[i + 24 : i + 28], "little"), body[i + 44 : i + 44 + 32000]
            loud = max(abs(int.from_bytes(pcm[k : k + 2], "little", signed=True)) for k in range(0, len(pcm) - 1, 2))
            answer = json.dumps({"text": "find Ada by number" if i >= 0 and rate == 16000 and loud > 3000 else ""}).encode()
            self.send_response(200)
            self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(answer)))
            self.end_headers()
            self.wfile.write(answer)
            return
        with open(LOG, "ab") as f:
            f.write(body + b"\n")
        text = json.loads(body)["messages"][1]["content"][0]["text"]
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        reply = plan(text)
        for i in range(0, len(reply), 9):
            self.wfile.write(b"data: " + json.dumps({"choices": [{"delta": {"content": reply[i : i + 9]}}]}).encode() + b"\n\n")
        self.wfile.write(b'data: {"choices":[{"delta":{},"finish_reason":"stop"}]}\n\ndata: [DONE]\n\n')

    def log_message(self, *_):
        pass


ThreadingHTTPServer(("127.0.0.1", PORT), H).serve_forever()
