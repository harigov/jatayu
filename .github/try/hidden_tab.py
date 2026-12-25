"""Scratch: what a hidden tab shows on a Mac and on Windows. Removed before this branch is merged."""
import ctypes, json, os, shutil, subprocess, sys, tempfile, time
MAC, WIN = sys.platform == "darwin", sys.platform == "win32"
SW = ["--no-first-run", "--no-default-browser-check", "--password-store=basic", "--use-mock-keychain", "--mute-audio", "--deny-permission-prompts", "--block-new-web-contents", "--disable-extensions", "--disable-sync", "--disable-background-networking", "--disable-component-update", "--disable-default-apps", "--disable-quic", "--disable-features=Translate,MediaRouter,BackForwardCache", "--window-size=1280,800"]
class Chrome:
    def __init__(self, exe, extra):
        self.prof = tempfile.mkdtemp(prefix="hid-"); self.n = 0; self.buf = b""
        ar, self.w = os.pipe(); self.r, bw = os.pipe()
        args = [exe, "--remote-debugging-pipe", f"--user-data-dir={self.prof}", *SW, *extra]
        if WIN:
            import msvcrt
            hs = [msvcrt.get_osfhandle(ar), msvcrt.get_osfhandle(bw)]
            for h in hs: os.set_handle_inheritable(h, True)
            args.insert(1, f"--remote-debugging-io-pipes={hs[0]},{hs[1]}")
            si = subprocess.STARTUPINFO(); si.lpAttributeList = {"handle_list": hs}
            self.p = subprocess.Popen(args, startupinfo=si, close_fds=False)
        else:
            def pre(): os.dup2(ar, 20); os.dup2(bw, 21); os.dup2(20, 3); os.dup2(21, 4)
            self.p = subprocess.Popen(args, preexec_fn=pre, close_fds=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        os.close(ar); os.close(bw)
    def call(self, m, params={}, s=None):
        self.n += 1; d = {"id": self.n, "method": m, "params": params}
        if s: d["sessionId"] = s
        os.write(self.w, json.dumps(d).encode() + b"\0")
        while True:
            while b"\0" not in self.buf:
                got = os.read(self.r, 1 << 16)
                if not got: raise SystemExit("chrome closed")
                self.buf += got
            one, self.buf = self.buf.split(b"\0", 1); r = json.loads(one)
            if r.get("id") == self.n: return r.get("result", r.get("error"))
def sh(c): return subprocess.run(c, shell=True, capture_output=True, text=True).stdout.strip()
def onscreen(pid):
    if WIN:
        u = ctypes.windll.user32; out = []
        T = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
        def f(h, _):
            p = ctypes.c_ulong(); u.GetWindowThreadProcessId(ctypes.c_void_p(h), ctypes.byref(p))
            if p.value == pid:
                b = ctypes.create_unicode_buffer(80); u.GetClassNameW(ctypes.c_void_p(h), b, 80); out.append((b.value, bool(u.IsWindowVisible(ctypes.c_void_p(h)))))
            return True
        u.EnumWindows(T(f), 0); return f"visible={sum(v for _, v in out)} of {out}"
    swift = 'import AppKit; let p = Int(CommandLine.arguments[1])!; let l = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as! [[String: Any]]; let m = l.filter { ($0["kCGWindowOwnerPID"] as? Int) == p }; print("windows", m.count, "onscreen", m.filter { ($0["kCGWindowIsOnscreen"] as? Bool) == true }.count); let a = NSRunningApplication(processIdentifier: pid_t(p)); print("policy", a?.activationPolicy.rawValue as Any, "(0 dock, 1 accessory, 2 prohibited) active", a?.isActive as Any, "front:", NSWorkspace.shared.frontmostApplication?.localizedName as Any)'
    open("/tmp/w.swift", "w").write(swift)
    if not os.path.exists("/tmp/w"): print(sh("swiftc -o /tmp/w /tmp/w.swift 2>&1 | tail -3"))
    return sh(f"/tmp/w {pid}")
def run(name, exe, extra, hide=None):
    t0 = time.time(); say = lambda *a: print(f"[{name}] {time.time()-t0:4.1f}s", *a, flush=True)
    c = Chrome(exe, extra)
    try:
        v = c.call("Browser.getVersion"); say(v["product"], "|", v["userAgent"])
        if hide: say("hide:", hide(c.p.pid))
        for i in range(40):
            h = c.call("Target.createTarget", {"url": "about:blank", "hidden": True, "background": True})
            if "targetId" in h: break
            time.sleep(.2)
        say("hidden tab after", i, "tries", h, "|", onscreen(c.p.pid))
        if "targetId" not in h: return
        s = c.call("Target.attachToTarget", {"targetId": h["targetId"], "flatten": True})["sessionId"]
        for m in ("Page.enable", "Accessibility.enable"): c.call(m, {}, s)
        c.call("Emulation.setDeviceMetricsOverride", {"width": 1280, "height": 800, "deviceScaleFactor": 1, "mobile": False}, s)
        c.call("Emulation.setFocusEmulationEnabled", {"enabled": True}, s)
        js = lambda e: (lambda r: r.get("result", {}).get("value", r))(c.call("Runtime.evaluate", {"expression": e, "returnByValue": True, "awaitPromise": True}, s))
        for u in ("https://example.com/", "https://en.wikipedia.org/wiki/Garuda", "https://www.theatlantic.com/technology/"):
            c.call("Page.navigate", {"url": u}, s)
            for _ in range(8):
                time.sleep(.7)
                if js("document.readyState") == "complete" and (js("document.body.innerText.length") or 0) > 800: break
            say(u, "|", js("document.title"), "|", js("document.body.innerText.length"), "| ax", len(c.call("Accessibility.getFullAXTree", {}, s).get("nodes", [])), "|", js("[document.visibilityState,innerWidth,navigator.webdriver].join()"))
        say("frames a second", js("new Promise(r=>{let k=0;const f=()=>{k++;requestAnimationFrame(f)};requestAnimationFrame(f);setTimeout(()=>r(k),1000)})"), "|", onscreen(c.p.pid))
        js("window.open('/x');setTimeout(()=>window.print(),0);1"); time.sleep(1.5); say("after window.open and print:", onscreen(c.p.pid))
        os.close(c.w); time.sleep(3); say("ends when the pipe closes:", c.p.poll() is not None)
    finally:
        c.p.kill(); c.p.wait(); time.sleep(.5); shutil.rmtree(c.prof, ignore_errors=True)
if MAC:
    exe = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    print("front before:", sh("lsappinfo info -only name $(lsappinfo front)"))
    run("mac", exe, ["--no-startup-window"])
    run("mac-uielement", exe, ["--no-startup-window"], lambda pid: sh(f"lsappinfo setinfo $(lsappinfo find pid={pid}) ApplicationType=UIElement 2>&1; lsappinfo info -only ApplicationType $(lsappinfo find pid={pid})") + " | " + onscreen(pid))
    print("front after:", sh("lsappinfo info -only name $(lsappinfo front)"))
else:
    for name, exe in (("chrome", r"C:\Program Files\Google\Chrome\Application\chrome.exe"), ("edge", r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")):
        if os.path.exists(exe): run(name, exe, ["--no-startup-window"])
        else: print("no", exe)
