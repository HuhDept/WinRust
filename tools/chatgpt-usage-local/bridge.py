"""Read only account rate limits from the official Codex app-server."""
import datetime as dt
import json
import os
from pathlib import Path
import queue
import subprocess
import threading
import time
import sys
import math

HIDDEN = getattr(subprocess, "CREATE_NO_WINDOW", 0)
SETTINGS = Path(os.environ["APPDATA"]) / "WinRust" / "mods" / "settings" / "chatgpt-usage.ini"
def find_codex():
    # Use the already-installed first-party Windows app, even after an update.
    ps = "$p = Get-Process codex -ErrorAction SilentlyContinue | Where-Object {$_.Path -like '*WindowsApps\\OpenAI.Codex_*\\app\\resources\\codex.exe'} | Select-Object -First 1; if ($p) {$p.Path} else {Get-AppxPackage -Name OpenAI.Codex | ForEach-Object {Join-Path $_.InstallLocation 'app\\resources\\codex.exe'}}"
    exe = subprocess.check_output(["powershell.exe","-NoProfile","-NonInteractive","-Command",ps], text=True, timeout=10, stderr=subprocess.DEVNULL, creationflags=HIDDEN).strip().splitlines()
    for path in exe:
        if path and Path(path).is_file():
            return path
    raise RuntimeError("Official Codex app not found")
def query(exe):
    proc = subprocess.Popen([exe,"app-server","--stdio","--forced-login-method","chatgpt","-c",'model_provider="openai"'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,encoding="utf-8",creationflags=HIDDEN)
    messages = queue.Queue()
    def reader():
        for line in proc.stdout:
            try: messages.put(json.loads(line))
            except ValueError: pass
        messages.put(None)
    threading.Thread(target=reader,daemon=True).start()
    def send(payload):
        proc.stdin.write(json.dumps(payload)+"\n")
        proc.stdin.flush()
    def response(ident):
        deadline=time.monotonic()+15
        while True:
            wait=deadline-time.monotonic()
            if wait<=0: raise TimeoutError("App server timed out")
            r=messages.get(timeout=wait)
            if r is None: raise RuntimeError("App server ended")
            if isinstance(r,dict) and r.get("id")==ident:
                if "error" in r: raise RuntimeError("Rate limits unavailable")
                return r.get("result") or {}
    try:
        send({"id":1,"method":"initialize","params":{"clientInfo":{"name":"winrust_usage","title":"WinRust Usage","version":"0.1.0"}}})
        response(1)
        send({"method":"initialized"})
        send({"id":2,"method":"account/rateLimits/read","params":{}})
        return response(2)
    finally:
        proc.terminate()
        try: proc.wait(timeout=3)
        except subprocess.TimeoutExpired: proc.kill();proc.wait()
def clock(value):
    if not isinstance(value,(int,float)) or not math.isfinite(value) or value <= 0:return "Unknown"
    try:return dt.datetime.fromtimestamp(value).strftime("%Y-%m-%d %H:%M")
    except (OSError,ValueError,OverflowError):return "Unknown"
def normalize(result):
    buckets=result.get("rateLimitsByLimitId")
    if isinstance(buckets,dict) and buckets:
        bucket=buckets.get("codex")
    else:
        bucket=result.get("rateLimits")
    if not isinstance(bucket,dict): return {}
    out={}
    for key in ("primary","secondary"):
        w=bucket.get(key)
        if not isinstance(w,dict):continue
        duration=w.get("windowDurationMins")
        used=w.get("usedPercent")
        if duration not in (300,10080) or isinstance(used,bool) or not isinstance(used,(int,float)) or not math.isfinite(used):continue
        prefix="five" if duration==300 else "week"
        out[prefix]=max(0,min(100,round(100-used)))
        out[prefix+"_reset"]=clock(w.get("resetsAt"))
    return out
def publish(values):
    now=dt.datetime.now()
    payload={"until": (now+dt.timedelta(minutes=5)).strftime("%Y-%m-%d %H:%M:%S") if values else "", "updated": now.strftime("%Y-%m-%d %H:%M:%S"),"five":-1,"week":-1,"five_reset":"Unknown","week_reset":"Unknown",**values}
    SETTINGS.parent.mkdir(parents=True,exist_ok=True)
    tmp=SETTINGS.with_suffix(".tmp")
    tmp.write_text("".join(f"{key} = {value}\n" for key,value in payload.items()),encoding="utf-8")
    for attempt in range(3):
        try:os.replace(tmp,SETTINGS);return
        except PermissionError:
            if attempt==2:raise
            time.sleep(.2)
def main():
    try:values=normalize(query(find_codex()))
    except (OSError,RuntimeError,ValueError,TimeoutError,queue.Empty,subprocess.SubprocessError):values={}
    publish(values)
    if "--show" in sys.argv: print(json.dumps(values))
    return 0 if values else 1
if __name__=="__main__":sys.exit(main())
