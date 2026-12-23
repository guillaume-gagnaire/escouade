// Study of ESC-984: which gesture makes WebKit draw every tile again, and what follows the end of its GPU process.
import AppKit
import WebKit
import Darwin

setvbuf(stdout, nil, _IONBF, 0)
let html = """
<!doctype html><html><head><style>body{margin:0;font:16px system-ui;background:#fff}
.row{height:40px;border-bottom:1px solid #ccc}.c{will-change:transform;width:300px;height:80px;background:#e80;margin:10px}
#inner{height:200px;overflow:auto;border:2px solid blue}</style></head><body>
<h1>Probe ESC-984</h1><div class=c>composited one</div><div class=c>composited two</div>
<div id=inner></div><canvas id=gl width=200 height=100></canvas><div id=rows></div>
<script>
const R=document.getElementById('rows'),I=document.getElementById('inner');
for(let i=0;i<60;i++){R.innerHTML+='<div class=row>row '+i+'</div>';I.innerHTML+='<div class=row>inner '+i+'</div>'}
window.ev=[];window.raf=0;(function f(){raf++;requestAnimationFrame(f)})();window.sizes=0;addEventListener('resize',()=>sizes++);
const c=document.getElementById('gl');
c.addEventListener('webglcontextlost',e=>{e.preventDefault();ev.push('lost')});
c.addEventListener('webglcontextrestored',()=>ev.push('restored'));
const gl=c.getContext('webgl2');if(gl){gl.clearColor(1,0,0,1);gl.clear(gl.COLOR_BUFFER_BIT)}
window.isLost=()=>gl?String(gl.isContextLost()):'nogl';
</script></body></html>
"""
let app = NSApplication.shared
app.setActivationPolicy(.regular)
app.finishLaunching()
let win = NSWindow(contentRect: NSRect(x: 60, y: 60, width: 1000, height: 650), styleMask: [.titled], backing: .buffered, defer: false)
var view = WKWebView(frame: win.contentView!.bounds)
// The runner says the window covered: WebKit would not draw. Told not to look at that, unless asked.
func uncovered() {
  let s = NSSelectorFromString("_setWindowOcclusionDetectionEnabled:")
  guard view.responds(to: s) else { print("  no occlusion selector"); return }
  typealias F = @convention(c) (AnyObject, Selector, Bool) -> Void
  unsafeBitCast(view.method(for: s), to: F.self)(view, s, false)
}
var blind = false
func fresh() {
  view.removeFromSuperview()
  view = WKWebView(frame: win.contentView!.bounds)
  view.autoresizingMask = [.width, .height]
  if blind { uncovered() }
  win.contentView!.addSubview(view)
  view.loadHTMLString(html, baseURL: nil)
  spin(1.5)
}
win.contentView!.addSubview(view)
win.level = .floating
win.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)
view.loadHTMLString(html, baseURL: nil)

// The events are taken too: without them macOS never tells the window is on screen.
func spin(_ s: Double) {
  let end = Date().addingTimeInterval(s)
  repeat {
    if let e = NSApp.nextEvent(matching: .any, until: min(end, Date().addingTimeInterval(0.01)), inMode: .default, dequeue: true) { NSApp.sendEvent(e) }
  } while Date() < end
}
func js(_ s: String) -> String {
  var out: String? = nil
  view.evaluateJavaScript(s) { r, e in out = r.map { "\($0)" } ?? "error \(e.map { $0.localizedDescription } ?? "")" }
  let end = Date().addingTimeInterval(8)
  while out == nil && Date() < end { spin(0.02) }
  return out ?? "no answer"
}
func layers(_ l: CALayer, _ f: (CALayer) -> Void) { f(l); for s in l.sublayers ?? [] { layers(s, f) } }
func snap() -> [ObjectIdentifier: String] {
  var d: [ObjectIdentifier: String] = [:]
  layers(view.layer!) { l in if let c = l.contents { d[ObjectIdentifier(l)] = "\(Unmanaged.passUnretained(c as AnyObject).toOpaque())" } }
  return d
}
func classes() -> [String: Int] { var d: [String: Int] = [:]; layers(view.layer!) { d["\(type(of: $0))", default: 0] += 1 }; return d }
func blankAll() { layers(view.layer!) { if $0.contents != nil { $0.contents = nil } }; CATransaction.flush() }
func setDouble(_ sel: String, _ v: Double) {
  let s = NSSelectorFromString(sel)
  guard view.responds(to: s) else { print("  no selector \(sel)"); return }
  typealias F = @convention(c) (AnyObject, Selector, CGFloat) -> Void
  unsafeBitCast(view.method(for: s), to: F.self)(view, s, CGFloat(v))
}
func gpuPid() -> Int32 {
  let s = NSSelectorFromString("_gpuProcessIdentifier")
  guard view.responds(to: s) else { return -1 }
  typealias F = @convention(c) (AnyObject, Selector) -> Int32
  return unsafeBitCast(view.method(for: s), to: F.self)(view, s)
}
func path(_ pid: Int32) -> String { var b = [CChar](repeating: 0, count: 4096); let n = proc_pidpath(pid, &b, 4096); return n > 0 ? String(cString: b) : "none" }
func shot(_ name: String) {
  let p = Process(); p.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
  p.arguments = ["-x", "-o", "-l\(win.windowNumber)", "out/probe/\(name).png"]; try? p.run(); p.waitUntilExit()
}

let full = Process(); full.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture"); full.arguments = ["-x", "out/probe/screen.png"]; try? full.run(); full.waitUntilExit()
fresh(); spin(2)
if !win.occlusionState.contains(.visible) { blind = true; print("still told covered: detection off"); fresh(); spin(1) }
print("occlusion", win.occlusionState.rawValue, "screens", NSScreen.screens.count, "asleep", CGDisplayIsAsleep(CGMainDisplayID()), "active", NSApp.isActive)
print("os", ProcessInfo.processInfo.operatingSystemVersionString, "scale", win.backingScaleFactor)
print("classes", classes())
print("gpu", gpuPid(), path(gpuPid()), "js", js("isLost()+' dpr '+devicePixelRatio"))
let base = snap(); print("with contents", base.count); shot("0-start")
spin(1.5); let now = snap(); print("control: changed", now.filter { base[$0.key] != $0.value }.count, "of", now.count)

// Each gesture, on a fresh view whose layers lost their contents behind WebKit's back.
func state() -> String { "visible \(win.occlusionState.contains(.visible)) \(js("document.visibilityState")) raf \(js("raf"))" }
func trial(_ name: String, _ act: () -> Void) {
  fresh()
  let before = snap()
  _ = js("sizes=0")
  blankAll(); spin(0.5)
  let blank = snap().count
  act(); spin(0.8)
  let back = snap().count
  shot("\(name)-after")
  let r0 = Int(js("raf")) ?? 0; spin(0.5); let r1 = Int(js("raf")) ?? 0
  print("trial \(name): \(before.count) with contents, blanked to \(blank), back \(back); raf in 0.5 s \(r1 - r0); resizes \(js("sizes")) dpr \(js("devicePixelRatio")); \(state())")
}
let dpr = Double(win.backingScaleFactor)
func scale(_ f: Double, _ s: Double) { setDouble("_setOverrideDeviceScaleFactor:", dpr * f); spin(s); setDouble("_setOverrideDeviceScaleFactor:", 0) }
trial("nothing") {}
trial("dom") { _ = js("document.body.style.background='#def';document.querySelectorAll('.row,.c').forEach(e=>e.style.color='green');0") }
trial("needsDisplay") { view.setNeedsDisplay(view.bounds); view.needsLayout = true; view.displayIfNeeded() }
trial("hidden") { view.isHidden = true; spin(0.15); view.isHidden = false }
trial("removed") { let p = view.superview!; view.removeFromSuperview(); spin(0.15); p.addSubview(view) }
trial("css") { _ = js("document.documentElement.style.transform='translateZ(0)';0"); spin(0.15); _ = js("document.documentElement.style.transform='';0") }

func other(_ f: Double) { setDouble("_setOverrideDeviceScaleFactor:", dpr * f) }
func own() { setDouble("_setOverrideDeviceScaleFactor:", 0) }
func presented(_ then: @escaping () -> Void) {
  let s = NSSelectorFromString("_doAfterNextPresentationUpdate:")
  guard view.responds(to: s) else { print("  no presentation selector"); then(); return }
  typealias F = @convention(c) (AnyObject, Selector, @escaping @convention(block) () -> Void) -> Void
  unsafeBitCast(view.method(for: s), to: F.self)(view, s, then)
}
/// The layers with contents once the page is drawn: as many as the first page had, and steady.
func whole() -> Int {
  let end = Date().addingTimeInterval(10)
  while snap().count < base.count && Date() < end { spin(0.05) }
  spin(1)
  return snap().count
}
/// Ten times: emptied, the gesture, then how long until every layer has contents again (4 s at most) and stays so.
func sweep(_ name: String, busy: Bool, _ act: () -> Void) {
  fresh()
  let full = whole()
  let layout = "innerWidth+' '+innerHeight+' '+[...document.querySelectorAll('.row,.c,#inner')].map(e=>{const b=e.getBoundingClientRect();return b.x+','+b.y+','+b.width+','+b.height}).join(';')"
  let laid = js(layout)
  _ = js("sizes=0")
  if busy { _ = js("setInterval(()=>{const t=performance.now();while(performance.now()-t<400);},410);0") }
  var out: [String] = []
  for _ in 0..<10 {
    // Emptied for good: no late drawing of the page fills it before the gesture.
    for _ in 0..<20 { blankAll(); spin(0.2); if snap().count == 0 { break } }
    let blank = snap().count
    let t0 = Date(); act()
    while snap().count < full && Date().timeIntervalSince(t0) < 4 { spin(0.02) }
    let t = Date().timeIntervalSince(t0); spin(0.5)
    let back = snap().count
    out.append(back >= full && blank == 0 ? String(format: "%.2fs", t) : "FAILED(\(blank)>\(back)/\(full))")
    if back < full { fresh(); _ = whole(); if busy { _ = js("setInterval(()=>{const t=performance.now();while(performance.now()-t<400);},410);0") } }
  }
  print("sweep \(name)\(busy ? " busy" : "") full \(full) (page \(base.count)): \(out.joined(separator: " ")); resizes \(js("sizes")) same layout \(js(layout) == laid) dpr \(js("devicePixelRatio"))")
}
for f in [1.001, 1.01] {
  for busy in [false, true] {
    sweep("x\(f) presented", busy: busy) {
      var done = false
      other(f); presented { done = true }
      let end = Date().addingTimeInterval(3)
      while !done && Date() < end { spin(0.01) }
      own()
    }
  }
}
sweep("x1.01 0.15s", busy: true) { other(1.01); spin(0.15); own() }
fresh()

// The end of the GPU process.
for i in 1...2 {
  let old = gpuPid()
  if i == 2 { fresh() }
  _ = whole()
  guard old > 1 else { print("no gpu process"); break }
  blankAll(); spin(0.3)
  print("kill \(i):", old, path(old), "blank", snap().count, "result", kill(old, SIGKILL))
  let t0 = Date(); var seen: Int32 = -2
  while Date().timeIntervalSince(t0) < 6 {
    let p = gpuPid()
    if p != seen { print(String(format: "  +%.2fs pid %d", Date().timeIntervalSince(t0), p)); seen = p }
    spin(0.02)
  }
  print("  layers back", snap().count, "js", js("rows.children.length+' '+JSON.stringify(ev)+' lost '+isLost()"))
  shot("kill\(i)-after"); print("  ", state())
  scale(1.001, 0.15); spin(1); print("  then scale: back", snap().count, state()); shot("kill\(i)-scale")
  if i == 1 { spin(25) }
}
var got = false
view.takeSnapshot(with: nil) { img, e in print("snapshot", img.map { "\($0.size)" } ?? "none", e?.localizedDescription ?? ""); got = true }
let end = Date().addingTimeInterval(8)
while !got && Date() < end { spin(0.05) }
