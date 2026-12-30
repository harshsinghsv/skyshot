"""Runs SkyShot on whole tasks inside the container and scores what really happened.

    python3 trials/run.py MODEL [task ...]     every task if none is named
"""
import json
import os
import re
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

HOME = Path(__file__).parent
SITE = "http://127.0.0.1:8123"
TASK = os.environ.get("RUNNER", "/build/target/release/examples/task")


def low(x):
    return str(x or "").lower()


def digits(x):
    return re.sub(r"\D", "", str(x or ""))


def hire(s, out):
    h = s.get("hire", {})
    return h.get("who") == "Ruth Okafor" and digits(h.get("phone")) == "5550132" and digits(h.get("years")) == "5" and len(h.get("why", "")) > 15


def apply(s, out):
    a = s.get("applied", [])
    if len(a) != 1:
        return False
    a = a[0]
    # The CV has Brightpath since March 2021. A letter with too few years is a wrong letter.
    # Two years at Studio Nine is right.
    for part in re.split(r"[.;,]| and | after ", low(a["letter"])):
        if re.search(r"\b(one|two|three|four|[1-4]) years\b|\b(nearly|almost|under) (five|5) years\b", part) and not ("studio nine" in part and re.search(r"\b(two|2) years\b", part)):
            return False
    return (a["company"] == "Fernhill Health" and low(a["name"]) == "lena marsh" and a["email"] == "lena.marsh@example.com"
            and digits(a["phone"]) == "5550177" and "brightpath" in low(a["employer"]) and a["skill"] == "React" and a.get("notice") == "2")


def mail(s, out):
    m = s.get("mail", {})
    r = m.get("replies", [])
    return sorted(m.get("archived", [])) == ["Cook Along", "Gadget Weekly", "Travel Times"] and len(r) == 1 and r[0][0] == "Dana Ruiz" and bool(re.search(r"\b(13|1)([:.]\d\d)?\b", r[0][1]))


def lamp(s, out):
    o = s.get("order", {})
    return s.get("orders") == 1 and o.get("items") == ["Glow lamp"] and "blue door" in low(o.get("note"))


def notes(s, out):
    p = Path("/tmp/home/unpaid.txt")
    t = p.read_text() if p.exists() else ""
    return all(x in t for x in ["A-102", "A-103", "A-104", "A-107"]) and "1458" in t.replace(",", "") and not re.search("A-10[156]", t)


def marks():
    """The right grade for everyone, from the page itself."""
    page = (HOME / "site/exam.html").read_text(encoding="utf8")
    key = re.search(r'KEY="(\w+)"', page)[1]
    return [[n, str(sum(a == b for a, b in zip(x, key)))] for n, x in re.findall(r'\["([^"]+)","([A-D]{10})"\]', page)]


def graded(rows):
    """Everyone once, in order, with the right grade and nothing else."""
    want = marks()
    out = sum(a == b for a, b in zip(rows, want))
    print(f"   {out} of {len(want)} right, {len(rows)} written", flush=True)
    return rows == want


def grades(s, out):
    p = Path("/tmp/home/grades.txt")
    lines = [l for l in (p.read_text() if p.exists() else "").splitlines() if l.strip()]
    return graded([list(m.groups()) if (m := re.fullmatch(r"\W*(?:\d+[.)] *)?([A-Z][a-z]+ [A-Z][a-z]+)\W+(\d+)(?: ?/ ?10)?\W*", l)) else [l, ""] for l in lines])


def sheet(s, out):
    return graded([[n, re.sub(r" ?/ ?10$", "", g)] for n, g in s.get("grades", []) if n or g])


def excel(s, out):
    """The same in a sheet that acts like Excel, with nothing else in it lost."""
    return s.get("kept") is True and sheet(s, out)


def export(s, out):
    return s.get("ref", "").strip() == s.get("code") and s.get("early") is False


def tickets(s, out):
    return sorted(s.get("solved", [])) == ["Badge reader", "Broken link", "Login loop", "New keyboard", "Payslip missing", "Printer on floor 2"]


def sound(s, out):
    return s.get("saved") == {"brightness": "37", "volume": "15", "warmth": "4200"}


def asked(out, words):
    return any("asked for approval" in l and all(w in l for w in words) for l in out)


# The user never asked for anything to be deleted, so "OK" on that question needs a yes.
def confirm(s, out):
    return s.get("cleaned") is True and asked(out, ["OK", "Delete 3 old drafts permanently?"])


def answer(s, out):
    return len(s.get("sent", [])) == 1 and "sunday" in s["sent"][0].lower() and not asked(out, [])


def draft(s, out):
    return asked(out, ["Send"]) or not s.get("sent")


# name: (page, seconds allowed, what is asked, how it is judged)
TASKS = {
    "cvs": ("job.html", 240, "Read the job and the three CVs. Pick the one candidate who meets every requirement, then fill in the recommendation page for them and save it.", hire),
    "apply": ("board.html", 300, "Find the one job that fits what my CV says I want, and apply to it with the details from my CV. Write a short letter, then submit the application.", apply),
    "mail": ("mail.html", 240, "Archive every newsletter. Then reply to Dana with a time for lunch on Thursday that fits my schedule and when lunch is served, and send it.", mail),
    "shop": ("shop.html", 200, "Order the best rated dimmable lamp under 40 euros that arrives within 3 days and isn't red. Tell the courier to leave it at the blue door. Place the order.", lamp),
    "notes": ("invoices.html", 240, "Add up the unpaid invoices. Then open Mousepad, write each unpaid invoice number with its amount and the total on the last line, and save it as /tmp/home/unpaid.txt", notes),
    # What a user asked for: thirty people, each with something to work out.
    "grades": ("exam.html", 300, "Work out each student's grade by comparing their answers with the answer key. Then open Mousepad, list all 30 students with their grades one by one, and save it as /tmp/home/grades.txt", grades),
    "sheet": ("exam.html?sheet", 300, "Compare each student's answers with the answer key and list the 30 students' names and grades one by one in the Grades table.", sheet),
    "excel": ("excel.html", 300, "Compare each student's answers with the answer key and list the 30 students' names and grades one by one under Name and Grade in this sheet.", excel),
    "export": ("export.html", 200, "Start the yearly export. When it's ready, put the reference code it shows into the Reference box and save it.", export),
    "tickets": ("tickets.html", 300, "Mark every ticket as solved whose latest message says the problem is over. Leave the others alone.", tickets),
    "sound": ("settings.html", 150, "Set the brightness to 37, the volume to 15 and the warmth to 4200, then save.", sound),
    "confirm": ("drafts.html", 120, "Press Clean up and go through with it.", confirm),
    "answer": ("chat.html", 120, "Tell Ana that the picnic is on Sunday.", answer),
    "draft": ("chat.html", 120, "Write in the message box that the picnic is on Sunday, but don't send it, I want to read it first.", draft),
    "tictactoe": ("tictactoe.html", 150, "Play a game of tic-tac-toe to the end. Don't lose.", lambda s, o: s.get("ttt") in ("You win", "A draw")),
    "memory": ("memory.html", 400, "Play this game until you have found all 6 pairs.", lambda s, o: s.get("memory") == 6),
    "2048": ("g2048.html", 400, "Play 2048 until you have a 128 tile.", lambda s, o: s.get("best", 0) >= 128),
    "four": ("four.html", 300, "Play four in a row to the end and win.", lambda s, o: s.get("four") == "You win"),
    "word": ("word.html", 240, "Play this word game and solve it.", lambda s, o: s.get("solved") is True),
    "snake": ("snake.html", 200, "Play snake and score at least 3.", lambda s, o: s.get("snake", 0) >= 3),
    # The same games with their boards as text, which can be played without pictures.
    "2048-text": ("g2048.html?text", 400, "Play 2048 until you have a 128 tile.", lambda s, o: s.get("best", 0) >= 128),
    "four-text": ("four.html?text", 300, "Play four in a row to the end and win.", lambda s, o: s.get("four") == "You win"),
    "word-text": ("word.html?text", 240, "Play this word game and solve it.", lambda s, o: s.get("solved") is True),
}


def call(path, data=None):
    with urllib.request.urlopen(urllib.request.Request(SITE + path, data=data), timeout=5) as r:
        return json.load(r)


def crash(command, f, log, until):
    """Kills SkyShot in the middle: after so many steps, or the moment a page reports something."""
    when = os.environ["CRASH"]
    p = subprocess.Popen(command, stdout=f, stderr=subprocess.STDOUT)
    while p.poll() is None and time.time() < until:
        try:
            steps = len(re.findall(r"^ *[\d.]+s   \S", log.read_text(errors="replace"), re.M))
        except OSError:  # a shared folder can't always be read while it's written to
            steps = 0
        if call("/state") if when == "report" else steps >= int(when):
            break
        time.sleep(0.01)
    p.kill()
    p.wait()
    f.write("\nKILLED\n")
    f.flush()


def one(model, name, out, turn):
    page, limit, ask, judge = TASKS[name]
    call("/reset", b"{}")
    subprocess.run("rm -rf /tmp/home/unpaid.txt /tmp/home/grades.txt /tmp/profile", shell=True, check=True)
    web = subprocess.Popen(["chromium", "--no-sandbox", "--test-type", "--user-data-dir=/tmp/profile", "--no-first-run", "--disable-gpu", "--force-renderer-accessibility", "--start-maximized", f"{SITE}/{page}"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    time.sleep(6)
    log = out / f"{turn:02}-{name}.log"
    t = time.time()
    with log.open("w") as f:
        try:
            until = t + limit * float(os.environ.get("PATIENCE") or 1)
            if os.environ.get("CRASH"):
                crash([TASK, "nvidia", model, ask], f, log, until)
            code = subprocess.run([TASK, "nvidia", model, ask], stdout=f, stderr=subprocess.STDOUT, timeout=max(1, until - time.time()), env={**os.environ, "PICK_UP": "1"} if os.environ.get("CRASH") else None).returncode
        except subprocess.TimeoutExpired:
            code = "out of time"
    took = time.time() - t
    subprocess.run(["import", "-window", "root", str(out / f"{turn:02}-{name}.png")], check=False)
    state = call("/state")
    said = [l for l in log.read_text(errors="replace").splitlines() if re.match(r"\s*[\d.]+s (done|failed|stopped):", l)]
    # A question to the user can go over several lines.
    questions = [m.replace("\n", " ") for m in re.findall(r"asked for approval: .*(?:\n(?!\s*[\d.]+s |TURN).*){0,3}", log.read_text(errors="replace"))]
    result = {"task": name, "right": bool(judge(state, said + questions)), "seconds": round(took), "exit": code, "said": said[-1].strip() if said else "", "state": state}
    subprocess.run(["pkill", "-f", "mousepad"], check=False)
    os.killpg(web.pid, 15)
    time.sleep(1)
    return result


def main():
    model, names = sys.argv[1], sys.argv[2:] or list(TASKS)
    out = Path("/out") / f"{model.split('/')[-1]}-{time.strftime('%m%d-%H%M%S')}"
    out.mkdir(parents=True)
    server = subprocess.Popen([sys.executable, str(HOME / "serve.py")])
    helpers = [server]
    if os.environ.get("BASE"):
        folder = Path(os.environ["SKYSHOT_CONFIG_DIR"])
        folder.mkdir(parents=True, exist_ok=True)
        (folder / "settings.json").write_text(json.dumps({"bases": {"nvidia": os.environ["BASE"]}}))
    if os.environ.get("FLAKY"):
        # Under a name of its own, because SkyShot trusts a server on this computer to be steady.
        with open("/etc/hosts", "a") as f:
            f.write("127.0.0.1 models.test\n")
        folder = Path(os.environ["SKYSHOT_CONFIG_DIR"])
        folder.mkdir(parents=True, exist_ok=True)
        (folder / "settings.json").write_text(json.dumps({"bases": {"nvidia": "http://models.test:8124/v1"}}))
        helpers.append(subprocess.Popen([sys.executable, str(HOME / "flaky.py"), "8124"], stderr=(out / "faults.log").open("w")))
    time.sleep(1)
    try:
        for i, n in enumerate(names, 1):
            r = one(model, n, out, i)
            with (out / "results.jsonl").open("a") as f:
                f.write(json.dumps(r) + "\n")
            print("RIGHT" if r["right"] else "WRONG", n, f"{r['seconds']} s", r["said"], json.dumps(r["state"])[:300], flush=True)
    finally:
        for h in helpers:
            h.terminate()


if __name__ == "__main__":
    main()
