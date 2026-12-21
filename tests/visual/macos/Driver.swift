// macOS half of the side-by-side driver (work item 389): the display's scale,
// window placement, finding menus, entries and buttons by name with the
// Accessibility API, mouse and keys with CGEvent. driver.py compiles it with
// swiftc and runs one command per call; every answer is one line of JSON on
// stdout. Coordinates are points, top-left origin, as AX and CGEvent use them.
//
//   driver screen                          main display: size, scale, modes
//   driver trusted                         Accessibility / Screen Recording granted?
//   driver set-scale <1|2> <minW> <minH>   a mode of the main display at that scale
//   driver virtual <w> <h> <scale>         a virtual display as main; stays running
//   driver window <pid> <prefix>           the window whose title starts with prefix
//   driver windows <pid>                   every window of the app (titles, frames)
//   driver place <pid> <prefix> x y w h    move and size that window
//   driver press <pid> <name>[|<name>...]  press the first element with that name
//   driver find <pid> <name>[|<name>...]   where it is, without pressing it
//   driver button <pid> <prefix> close|minimize|zoom|fullscreen  a title bar button
//   driver fullscreen <pid> <prefix> on|off
//   driver activate <pid>
//   driver move x y | click x y
//   driver keys Cmd+Comma | Escape | ...
import AppKit
import ApplicationServices
import CoreGraphics
import Foundation

func out(_ dict: [String: Any]) {
    let data = try! JSONSerialization.data(withJSONObject: dict, options: [.sortedKeys])
    print(String(data: data, encoding: .utf8)!)
    fflush(stdout)
}

func fail(_ message: String) -> Never {
    out(["error": message])
    exit(1)
}

// MARK: display

func modeInfo(_ m: CGDisplayMode) -> [String: Any] {
    ["width": m.width, "height": m.height, "pixelWidth": m.pixelWidth, "pixelHeight": m.pixelHeight,
     "refresh": m.refreshRate]
}

func allModes(_ display: CGDirectDisplayID) -> [CGDisplayMode] {
    let opts = [kCGDisplayShowDuplicateLowResolutionModes as String: kCFBooleanTrue!] as CFDictionary
    return (CGDisplayCopyAllDisplayModes(display, opts) as? [CGDisplayMode]) ?? []
}

func screenInfo() -> [String: Any] {
    let d = CGMainDisplayID()
    var info: [String: Any] = ["display": d, "bounds": rect(CGDisplayBounds(d))]
    if let m = CGDisplayCopyDisplayMode(d) {
        info["mode"] = modeInfo(m)
        info["scale"] = Double(m.pixelWidth) / Double(max(m.width, 1))
    }
    if let s = NSScreen.main {
        info["backingScale"] = s.backingScaleFactor
        info["visible"] = rect(s.visibleFrame)
    }
    var count: UInt32 = 0
    CGGetActiveDisplayList(0, nil, &count)
    info["displays"] = count
    info["modes"] = allModes(d).map(modeInfo)
    return info
}

func rect(_ r: CGRect) -> [String: Double] {
    ["x": Double(r.origin.x), "y": Double(r.origin.y), "w": Double(r.size.width), "h": Double(r.size.height)]
}

/// The smallest mode of the main display drawn at `scale` (pixels per point)
/// that holds minW x minH points.
func setScale(_ scale: Int, _ minW: Int, _ minH: Int) {
    let d = CGMainDisplayID()
    let fits = allModes(d).filter {
        $0.pixelWidth == $0.width * scale && $0.width >= minW && $0.height >= minH
    }.sorted { $0.width * $0.height < $1.width * $1.height }
    guard let m = fits.first else {
        out(["result": "none", "screen": screenInfo()])
        return
    }
    var config: CGDisplayConfigRef?
    CGBeginDisplayConfiguration(&config)
    CGConfigureDisplayWithDisplayMode(config, d, m, nil)
    let err = CGCompleteDisplayConfiguration(config, .forSession)
    Thread.sleep(forTimeInterval: 2)
    let now = CGDisplayCopyDisplayMode(d)
    let ok = err == .success && now.map { $0.pixelWidth == $0.width * scale } == true
    out(["result": ok ? "display" : "failed", "error": err.rawValue, "wanted": modeInfo(m), "screen": screenInfo()])
}

/// A virtual display (CoreGraphics' CGVirtualDisplay, as display utilities
/// use it) made the main display, for when the runner's own display offers
/// no mode at the scale. The display lives as long as this process; the
/// caller keeps it running in the background and kills it at the end.
func virtualDisplay(_ w: Int, _ h: Int, _ scale: Int) {
    guard let descClass = NSClassFromString("CGVirtualDisplayDescriptor") as? NSObject.Type,
          let dispClass = NSClassFromString("CGVirtualDisplay") as? NSObject.Type,
          let settingsClass = NSClassFromString("CGVirtualDisplaySettings") as? NSObject.Type,
          let modeClass = NSClassFromString("CGVirtualDisplayMode") as? NSObject.Type
    else { fail("no CGVirtualDisplay on this system") }
    let desc = descClass.init()
    desc.setValue("Caspar side by side", forKey: "name")
    desc.setValue(w * scale, forKey: "maxPixelsWide")
    desc.setValue(h * scale, forKey: "maxPixelsHigh")
    // 110 points per inch at 1x, as a desktop screen.
    desc.setValue(NSValue(size: NSSize(width: Double(w) * 25.4 / 110, height: Double(h) * 25.4 / 110)),
                  forKey: "sizeInMillimeters")
    desc.setValue(0xC45, forKey: "vendorID")
    desc.setValue(0x389, forKey: "productID")
    desc.setValue(0x1, forKey: "serialNum")
    desc.setValue(DispatchQueue.main, forKey: "queue")

    let alloc = NSSelectorFromString("alloc")
    let initDesc = NSSelectorFromString("initWithDescriptor:")
    guard let raw = (dispClass as AnyObject).perform(alloc)?.takeUnretainedValue(),
          let display = (raw as AnyObject).perform(initDesc, with: desc)?.takeUnretainedValue() as? NSObject
    else { fail("CGVirtualDisplay initWithDescriptor: failed") }

    // initWithWidth:height:refreshRate: takes (unsigned, unsigned, double).
    typealias ModeInit = @convention(c) (AnyObject, Selector, UInt32, UInt32, Double) -> Unmanaged<AnyObject>
    let modeSel = NSSelectorFromString("initWithWidth:height:refreshRate:")
    guard let method = class_getInstanceMethod(modeClass, modeSel) else { fail("no CGVirtualDisplayMode init") }
    let modeInit = unsafeBitCast(method_getImplementation(method), to: ModeInit.self)
    let modeObj = (modeClass as AnyObject).perform(alloc)!.takeUnretainedValue()
    let mode = modeInit(modeObj, modeSel, UInt32(w), UInt32(h), 60).takeUnretainedValue()

    let settings = settingsClass.init()
    settings.setValue(scale > 1 ? 1 : 0, forKey: "hiDPI")
    settings.setValue([mode], forKey: "modes")
    let apply = NSSelectorFromString("applySettings:")
    _ = display.perform(apply, with: settings)
    guard let id = display.value(forKey: "displayID") as? UInt32, id != 0 else { fail("virtual display has no id") }
    Thread.sleep(forTimeInterval: 2)

    // Pick the mode at the scale (the descriptor offers it, hiDPI on), then
    // make the virtual display the main one: origin (0, 0), the old main
    // display to its right.
    var chosen: CGDisplayMode?
    for m in allModes(id) where m.width == w && m.height == h && m.pixelWidth == w * scale {
        chosen = m
    }
    var config: CGDisplayConfigRef?
    CGBeginDisplayConfiguration(&config)
    if let m = chosen { CGConfigureDisplayWithDisplayMode(config, id, m, nil) }
    let oldMain = CGMainDisplayID()
    if oldMain != id {
        CGConfigureDisplayOrigin(config, id, 0, 0)
        CGConfigureDisplayOrigin(config, oldMain, Int32(w), 0)
    }
    let err = CGCompleteDisplayConfiguration(config, .forSession)
    Thread.sleep(forTimeInterval: 2)
    let main = CGMainDisplayID()
    let now = CGDisplayCopyDisplayMode(id)
    let ok = err == .success && main == id && now.map { $0.pixelWidth == $0.width * scale } == true
    out(["result": ok ? "virtual" : "failed", "error": err.rawValue, "id": id, "main": main,
         "modes": allModes(id).map(modeInfo), "screen": screenInfo()])
    // Keep the display (and this process) alive until killed.
    withExtendedLifetime(display) {
        signal(SIGTERM) { _ in exit(0) }
        RunLoop.main.run()
    }
}

// MARK: accessibility

func attr(_ el: AXUIElement, _ name: String) -> AnyObject? {
    var value: AnyObject?
    return AXUIElementCopyAttributeValue(el, name as CFString, &value) == .success ? value : nil
}

func str(_ el: AXUIElement, _ name: String) -> String? { attr(el, name) as? String }

func frame(_ el: AXUIElement) -> CGRect? {
    guard let p = attr(el, kAXPositionAttribute), let s = attr(el, kAXSizeAttribute) else { return nil }
    var point = CGPoint.zero
    var size = CGSize.zero
    AXValueGetValue(p as! AXValue, .cgPoint, &point)
    AXValueGetValue(s as! AXValue, .cgSize, &size)
    return CGRect(origin: point, size: size)
}

func children(_ el: AXUIElement) -> [AXUIElement] {
    (attr(el, kAXChildrenAttribute) as? [AXUIElement]) ?? []
}

func app(_ pid: pid_t) -> AXUIElement {
    let a = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(a, 3)
    // Wakes AccessKit up in an egui window (the Rust client), as a screen
    // reader would.
    AXUIElementSetAttributeValue(a, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue)
    AXUIElementSetAttributeValue(a, "AXManualAccessibility" as CFString, kCFBooleanTrue)
    return a
}

func windows(_ pid: pid_t) -> [AXUIElement] {
    (attr(app(pid), kAXWindowsAttribute) as? [AXUIElement]) ?? []
}

func window(_ pid: pid_t, _ prefix: String) -> AXUIElement? {
    windows(pid).first { (str($0, kAXTitleAttribute) ?? "").hasPrefix(prefix) }
}

func describe(_ el: AXUIElement) -> [String: Any] {
    var d: [String: Any] = [:]
    for (key, name) in [("role", kAXRoleAttribute), ("title", kAXTitleAttribute),
                        ("description", kAXDescriptionAttribute), ("subrole", kAXSubroleAttribute)] {
        if let v = str(el, name) { d[key] = v }
    }
    if let f = frame(el) { d["frame"] = rect(f) }
    if let e = attr(el, kAXEnabledAttribute) as? Bool { d["enabled"] = e }
    return d
}

func names(_ el: AXUIElement) -> [String] {
    var n: [String] = []
    for a in [kAXTitleAttribute, kAXDescriptionAttribute, kAXValueAttribute] {
        if let s = str(el, a), !s.isEmpty { n.append(s) }
    }
    return n
}

/// The first element (breadth first: the menu bar, then the windows) whose
/// title, description or value is one of `wanted`, in the order of `wanted`.
/// Ellipses match either way ("..." or "…"), as Qt and AppKit differ.
func find(_ pid: pid_t, _ wanted: [String]) -> AXUIElement? {
    func norm(_ s: String) -> String {
        s.replacingOccurrences(of: "…", with: "...").trimmingCharacters(in: .whitespaces)
    }
    let a = app(pid)
    var roots: [AXUIElement] = []
    if let bar = attr(a, kAXMenuBarAttribute) { roots.append(bar as! AXUIElement) }
    roots += windows(pid)
    var found: [String: AXUIElement] = [:]
    var queue = roots
    var seen = 0
    let want = Set(wanted.map(norm))
    while !queue.isEmpty && seen < 20000 {
        let el = queue.removeFirst()
        seen += 1
        for n in names(el).map(norm) where want.contains(n) && found[n] == nil {
            found[n] = el
        }
        if found.count == want.count { break }
        queue += children(el)
    }
    for w in wanted { if let el = found[norm(w)] { return el } }
    return nil
}

// MARK: events

func post(_ e: CGEvent?) {
    e?.post(tap: .cghidEventTap)
    usleep(30_000)
}

func move(_ x: Double, _ y: Double) {
    post(CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: CGPoint(x: x, y: y),
                 mouseButton: .left))
}

func click(_ x: Double, _ y: Double) {
    let p = CGPoint(x: x, y: y)
    move(x, y)
    post(CGEvent(mouseEventSource: nil, mouseType: .leftMouseDown, mouseCursorPosition: p, mouseButton: .left))
    post(CGEvent(mouseEventSource: nil, mouseType: .leftMouseUp, mouseCursorPosition: p, mouseButton: .left))
}

let keyCodes: [String: CGKeyCode] = [
    "A": 0, "S": 1, "D": 2, "F": 3, "H": 4, "G": 5, "Z": 6, "X": 7, "C": 8, "V": 9, "B": 11, "Q": 12,
    "W": 13, "E": 14, "R": 15, "Y": 16, "T": 17, "1": 18, "2": 19, "3": 20, "4": 21, "6": 22, "5": 23,
    "9": 25, "7": 26, "8": 28, "0": 29, "O": 31, "U": 32, "I": 34, "P": 35, "Enter": 36, "L": 37,
    "J": 38, "K": 40, "Backslash": 42, "Comma": 43, "N": 45, "M": 46, "Tab": 48, "Space": 49,
    "Escape": 53, "F1": 122, "F2": 120, "F3": 99, "F4": 118, "F5": 96, "F6": 97, "F7": 98, "F8": 100,
    "F9": 101, "F10": 109, "F11": 103, "F12": 111, "Home": 115, "End": 119,
]

func keys(_ spec: String) {
    var flags: CGEventFlags = []
    var code: CGKeyCode?
    for part in spec.split(separator: "+").map(String.init) {
        switch part {
        case "Cmd": flags.insert(.maskCommand)
        case "Ctrl": flags.insert(.maskControl)
        case "Shift": flags.insert(.maskShift)
        case "Alt", "Option": flags.insert(.maskAlternate)
        default:
            guard let c = keyCodes[part.count == 1 ? part.uppercased() : part] else { fail("unknown key \(part)") }
            code = c
        }
    }
    guard let c = code else { fail("no key in \(spec)") }
    let down = CGEvent(keyboardEventSource: nil, virtualKey: c, keyDown: true)
    let up = CGEvent(keyboardEventSource: nil, virtualKey: c, keyDown: false)
    down?.flags = flags
    up?.flags = flags
    post(down)
    post(up)
}

// MARK: main

let args = CommandLine.arguments
guard args.count >= 2 else { fail("usage: driver <command> ...") }
func arg(_ i: Int) -> String {
    guard i < args.count else { fail("missing argument \(i)") }
    return args[i]
}
func num(_ i: Int) -> Double {
    guard let n = Double(arg(i)) else { fail("not a number: \(arg(i))") }
    return n
}
func pid(_ i: Int) -> pid_t {
    guard let p = pid_t(arg(i)) else { fail("not a pid: \(arg(i))") }
    return p
}

switch args[1] {
case "screen":
    out(screenInfo())
case "trusted":
    let prompt = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: false] as CFDictionary
    out(["accessibility": AXIsProcessTrustedWithOptions(prompt), "screenRecording": CGPreflightScreenCaptureAccess()])
case "set-scale":
    setScale(Int(num(2)), Int(num(3)), Int(num(4)))
case "virtual":
    _ = NSApplication.shared
    virtualDisplay(Int(num(2)), Int(num(3)), Int(num(4)))
case "windows":
    out(["windows": windows(pid(2)).map(describe)])
case "window":
    guard let w = window(pid(2), arg(3)) else { out(["found": false]); exit(0) }
    out(["found": true, "window": describe(w)])
case "place":
    guard let w = window(pid(2), arg(3)) else { fail("no window \(arg(3))") }
    var p = CGPoint(x: num(4), y: num(5))
    var s = CGSize(width: num(6), height: num(7))
    AXUIElementSetAttributeValue(w, kAXPositionAttribute as CFString, AXValueCreate(.cgPoint, &p)!)
    AXUIElementSetAttributeValue(w, kAXSizeAttribute as CFString, AXValueCreate(.cgSize, &s)!)
    AXUIElementSetAttributeValue(w, kAXMainAttribute as CFString, kCFBooleanTrue)
    out(["window": describe(w)])
case "find", "press":
    let wanted = arg(3).components(separatedBy: "|")
    guard let el = find(pid(2), wanted) else { out(["found": false]); exit(0) }
    var how = "found"
    if args[1] == "press" {
        if AXUIElementPerformAction(el, kAXPressAction as CFString) == .success {
            how = "AXPress"
        } else if let f = frame(el), !f.isEmpty {
            click(Double(f.midX), Double(f.midY))
            how = "click"
        } else {
            how = "nothing"
        }
    }
    out(["found": true, "how": how, "element": describe(el)])
case "button":
    guard let w = window(pid(2), arg(3)) else { fail("no window \(arg(3))") }
    guard let which = ["close": kAXCloseButtonAttribute, "minimize": kAXMinimizeButtonAttribute,
                       "zoom": kAXZoomButtonAttribute, "fullscreen": "AXFullScreenButton"][arg(4)]
    else { fail("which button?") }
    guard let b = attr(w, which) else { out(["found": false]); exit(0) }
    out(["found": true, "element": describe(b as! AXUIElement)])
case "fullscreen":
    guard let w = window(pid(2), arg(3)) else { fail("no window \(arg(3))") }
    let r = AXUIElementSetAttributeValue(w, "AXFullScreen" as CFString,
                                         (arg(4) == "on" ? kCFBooleanTrue : kCFBooleanFalse)!)
    out(["result": r.rawValue])
case "activate":
    let ok = NSRunningApplication(processIdentifier: pid(2))?.activate(options: [.activateAllWindows]) ?? false
    out(["activated": ok])
case "move":
    move(num(2), num(3))
    out(["ok": true])
case "click":
    click(num(2), num(3))
    out(["ok": true])
case "keys":
    keys(arg(2))
    out(["ok": true])
default:
    fail("unknown command \(args[1])")
}
