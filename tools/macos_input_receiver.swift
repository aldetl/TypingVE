// A separate native receiver. Records key metadata only while this test window has focus.
import AppKit
import CoreGraphics
import Darwin

@MainActor
final class Receiver: NSObject, NSApplicationDelegate {
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 640, height: 440),
                          styleMask: [.titled, .closable, .resizable, .miniaturizable],
                          backing: .buffered, defer: false)
    let text = NSTextView(frame: NSRect(x: 0, y: 0, width: 640, height: 440))
    var monitor: Any?
    var events: [[String: Any]] = []
    var library: UnsafeMutableRawPointer?
    var capsRestore: (() -> Bool)?
    let arguments = Array(CommandLine.arguments.dropFirst())
    var suiteFinished = false
    var terminationSource: DispatchSourceSignal?
    var clipboardBackup: [[(NSPasteboard.PasteboardType, Data)]]?
    let sourceTag: UInt = 0x49534d54455354

    func applicationDidFinishLaunching(_ notification: Notification) {
        window.title = "TypingVE Input Receiver"
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 240, height: 160)
        let scroll = NSScrollView(frame: text.frame)
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        text.isRichText = false
        text.allowsUndo = true
        text.font = .systemFont(ofSize: NSFont.systemFontSize)
        text.textContainerInset = NSSize(width: 10, height: 10)
        text.isVerticallyResizable = true
        text.isHorizontallyResizable = false
        text.autoresizingMask = [.width]
        text.textContainer?.widthTracksTextView = true
        text.string = "abcdef\n\nCaps Lock test: tap Caps Lock, press J, then tap Caps Lock again. Next hold Caps Lock and press J, then release both. Press Caps Lock+Space and type a; repeat once. Expect movement without inserted J, and one uppercase A plus one lowercase a. Left Option still toggles mode.\n\nOnly this disposable window's native key metadata is recorded. Close it when finished."
        text.setSelectedRange(NSRange(location: 3, length: 0))
        scroll.documentView = text
        window.contentView = scroll
        window.center()
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .keyUp, .flagsChanged]) { [weak self] event in
            guard let self else { return event }
            let item: [String: Any] = ["type": event.type.rawValue, "keycode": event.keyCode,
                                     "flags": event.modifierFlags.rawValue,
                                     "tag": event.cgEvent?.getIntegerValueField(.eventSourceUserData) ?? 0]
            self.events.append(item)
            if let data = try? JSONSerialization.data(withJSONObject: item, options: [.sortedKeys]),
               let line = String(data: data, encoding: .utf8) { print(line); fflush(stdout) }
            return event
        }
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(text)
        // Unbundled test executables need an explicit foreground request from the launcher.
        NSApp.activate(ignoringOtherApps: true)
        if arguments.first == "--self-test" {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { self.postTest() }
        } else if arguments.first == "--capture-test" || arguments.first == "--profile-test" {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { self.captureTest() }
        } else if arguments.first == "--caps-output-test" {
            DispatchQueue.main.asyncAfter(deadline: .now() + 2.0) { Task { await self.capsOutputTest() } }
        } else if arguments.first == "--date-time-test" {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { Task {
                await self.dateTimeTest()
                self.finish("passed", "Date/time native insertion, repeats and tagging", 0)
            } }
        } else if arguments.first == "--editing-test" {
            installEditingMenu()
            signal(SIGTERM, SIG_IGN)
            terminationSource = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
            terminationSource?.setEventHandler { [weak self] in self?.finish("failed", "Receiver stopped early", 1) }
            terminationSource?.resume()
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { Task { await self.editingTest() } }
        }
    }

    func postTest() {
        guard arguments.count == 2 else { finish("failed", "Pass --self-test and the dylib path", 1); return }
        guard CGPreflightPostEventAccess() else {
            finish("unavailable", "Receiver process has no posting access; no input was posted", 77); return
        }
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == ProcessInfo.processInfo.processIdentifier else {
            finish("failed", "Test receiver does not own foreground focus; no input was posted", 1); return
        }
        library = dlopen(arguments[1], RTLD_NOW | RTLD_LOCAL)
        guard let library, let symbol = dlsym(library, "post_macos_key_v1") else {
            finish("failed", "Cannot load InputSim Mac v1 export", 1); return
        }
        typealias Post = @convention(c) (UInt32, UInt32, UInt) -> UInt32
        let post = unsafeBitCast(symbol, to: Post.self)
        let down = post(123, 1, sourceTag)
        let up = post(123, 2, sourceTag) // Attempt cleanup even when down reports failure.
        guard down == 6 && up == 6 else { finish("failed", "InputSim results: down=\(down), up=\(up)", 1); return }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.7) {
            let tagged = self.events.filter { ($0["tag"] as? Int64) == Int64(self.sourceTag) }
            let correct = tagged.count == 2 && (tagged[0]["type"] as? UInt) == NSEvent.EventType.keyDown.rawValue
                && (tagged[1]["type"] as? UInt) == NSEvent.EventType.keyUp.rawValue
                && tagged.allSatisfy { ($0["keycode"] as? UInt16) == 123 }
                && self.text.selectedRange().location == 2
            self.finish(correct ? "passed" : "failed", "Observed \(tagged.count) tagged events; caret=\(self.text.selectedRange().location)", correct ? 0 : 1)
        }
    }

    func capsOutputTest() async {
        guard arguments.count == 2,
              NSWorkspace.shared.frontmostApplication?.processIdentifier == ProcessInfo.processInfo.processIdentifier else {
            finish("unavailable", "Caps output receiver needs foreground focus and a backend path", 77); return
        }
        library = dlopen(arguments[1], RTLD_NOW | RTLD_LOCAL)
        guard let library,
              let readSymbol=dlsym(library,"get_macos_caps_lock_v1"),
              let setSymbol=dlsym(library,"set_macos_caps_lock_v1"),
              let postSymbol=dlsym(library,"post_macos_key_v3") else {
            finish("failed","Missing Caps Lock backend",1); return
        }
        typealias Read = @convention(c) (UnsafeMutablePointer<UInt32>) -> UInt32
        typealias Set = @convention(c) (UInt32) -> UInt32
        typealias Post = @convention(c) (UInt32,UInt32,UInt64,UInt) -> UInt32
        let read=unsafeBitCast(readSymbol,to:Read.self)
        let set=unsafeBitCast(setSymbol,to:Set.self)
        let post=unsafeBitCast(postSymbol,to:Post.self)
        var original:UInt32=0
        guard read(&original)==7 else {finish("unavailable","Caps state access unavailable",77);return}
        capsRestore={set(original)==7}
        text.string=""; text.setSelectedRange(NSRange(location:0,length:0)); events.removeAll()
        for state:UInt32 in [1,0] {
            guard NSWorkspace.shared.frontmostApplication?.processIdentifier == ProcessInfo.processInfo.processIdentifier,
                  set(state)==7 else {finish("failed","Caps state/focus changed",1);return}
            let flags:UInt64=state==1 ? 1<<16 : 0
            let down=post(0,1,flags,sourceTag)
            let up=post(0,2,flags,sourceTag)
            guard down==6 && up==6 else {finish("failed","Caps output not requested",1);return}
            await pause(120)
        }
        let passed=text.string=="Aa"
        finish(passed ? "passed":"failed","Native v3 capitalization produced \(text.string.debugDescription); original state restored",passed ? 0:1)
    }

    func restoreClipboard() {
        if let backup = clipboardBackup {
            let pasteboard = NSPasteboard.general
            pasteboard.clearContents()
            let items = backup.map { entries in
                let item = NSPasteboardItem()
                for (type, data) in entries { item.setData(data, forType: type) }
                return item
            }
            pasteboard.writeObjects(items)
            clipboardBackup = nil
        }
    }

    func restoreCaps() -> Bool {
        guard let restore=capsRestore else {return true}
        capsRestore=nil
        return restore()
    }
    func finish(_ status: String, _ detail: String, _ code: Int32) {
        let restored=restoreCaps()
        let status=restored ? status : "failed"
        let detail=restored ? detail : "Caps state restoration failed"
        let code: Int32=restored ? code : 1
        suiteFinished = true
        let data = try! JSONSerialization.data(withJSONObject: ["status": status, "detail": detail], options: [.sortedKeys])
        print(String(data: data, encoding: .utf8)!); fflush(stdout)
        restoreClipboard()
        if let monitor { NSEvent.removeMonitor(monitor) }
        if let library { dlclose(library) }
        window.close()
        exit(code)
    }

    // These are external input fixtures for the host's real event tap. The host
    // must generate the resulting arrow through its own bundled InputSim backend.
    func fixture(_ code: CGKeyCode, _ down: Bool, _ flags: UInt64 = 0) {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == ProcessInfo.processInfo.processIdentifier else {
            finish("failed", "Receiver lost foreground focus; no fixture was posted", 1); return
        }
        guard let source = CGEventSource(stateID: .privateState),
              let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down) else {
            finish("failed", "Receiver lost foreground focus or could not construct a fixture", 1); return
        }
        if [CGKeyCode(54),55,56,58,59,60,61,62].contains(code) { event.type = .flagsChanged }
        event.flags = CGEventFlags(rawValue: flags)
        event.setIntegerValueField(.eventSourceUserData, value: Int64(sourceTag))
        event.post(tap: .cgSessionEventTap)
    }

    func optionTap() {
        fixture(58, true, (1 << 19) | 0x20)
        fixture(58, false)
    }

    func captureTest() {
        guard CGPreflightPostEventAccess() else {
            finish("unavailable", "Receiver has no permission to send capture fixtures", 77); return
        }
        optionTap()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) {
            self.fixture(38, true)
            self.fixture(38, false)
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.7) {
            let remapped = self.arguments.first == "--profile-test"
            let arrows = self.events.filter { ($0["keycode"] as? UInt16) == (remapped ? 124 : 123) }
            let originals = self.events.filter { [UInt16(38), UInt16(58)].contains(($0["keycode"] as? UInt16) ?? 0) }
            let tagged = arrows.allSatisfy {
                guard let tag = $0["tag"] as? Int64 else { return false }
                return UInt64(bitPattern: tag) & 0xffff_ffff_0000_0000 == 0x5459_504d_0000_0000
            }
            let passed = arrows.count == 2 && originals.isEmpty && tagged && self.text.selectedRange().location == (remapped ? 4 : 2)
            self.optionTap() // Restore typing mode after the isolated test gesture.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) {
                self.finish(passed ? "passed" : "failed", "Capture: arrows=\(arrows.count), original events=\(originals.count), caret=\(self.text.selectedRange().location)", passed ? 0 : 1)
            }
        }
    }

    func installEditingMenu() {
        let bar = NSMenu()
        let root = NSMenuItem(title: "Edit", action: nil, keyEquivalent: "")
        let edit = NSMenu(title: "Edit")
        for (title, selector, key, shift) in [
            ("Undo", "undo:", "z", false), ("Redo", "redo:", "z", true),
            ("Cut", "cut:", "x", false), ("Copy", "copy:", "c", false),
            ("Paste", "paste:", "v", false), ("Select All", "selectAll:", "a", false)
        ] {
            let item = NSMenuItem(title: title, action: Selector(selector), keyEquivalent: key)
            item.keyEquivalentModifierMask = shift ? [.command, .shift] : [.command]
            edit.addItem(item)
        }
        root.submenu = edit; bar.addItem(root); NSApp.mainMenu = bar
    }

    struct EditingCase {
        let name: String
        var source = "one two three"
        var caret = 7
        var selectionLength = 0
        let keys: [(CGKeyCode, Bool)]
        var expected = "one two three"
        var range: NSRange? = NSRange(location: 6, length: 0)
        var clipboard: String? = nil
        var pageCode: UInt16? = nil
        var endsTyping = false
    }
    func pause(_ milliseconds: UInt64) async {
        try? await Task.sleep(nanoseconds: milliseconds * 1_000_000)
    }
    func editingTest() async {
        guard CGPreflightPostEventAccess() else { finish("unavailable", "No posting access", 77); return }
        var backup: [[(NSPasteboard.PasteboardType, Data)]] = []
        for item in NSPasteboard.general.pasteboardItems ?? [] {
            var entries: [(NSPasteboard.PasteboardType, Data)] = []
            for type in item.types {
                guard let data = item.data(forType: type) else { finish("failed", "Cannot preserve current clipboard data", 1); return }
                entries.append((type,data))
            }
            backup.append(entries)
        }
        clipboardBackup = backup
        text.font = .monospacedSystemFont(ofSize: 14, weight: .regular)
        let longText = (0..<80).map { "line \($0) abcdefghij" }.joined(separator: "\n")
        let cases: [EditingCase] = [
            .init(name: "left", keys: [(38,false)]),
            .init(name: "right", keys: [(37,false)], range: NSRange(location: 8,length:0)),
            .init(name: "up", source:"abcd\nefgh\nijkl",caret:7,keys:[(34,false)],expected:"abcd\nefgh\nijkl",range:NSRange(location:2,length:0)),
            .init(name: "down", source:"abcd\nefgh\nijkl",caret:2,keys:[(40,false)],expected:"abcd\nefgh\nijkl",range:NSRange(location:7,length:0)),
            .init(name: "count5",source:"0123456789abcdef",caret:10,keys:[(1,false),(38,false)],expected:"0123456789abcdef",range:NSRange(location:5,length:0)),
            .init(name: "count10",source:"0123456789abcdef",caret:12,keys:[(0,false),(38,false)],expected:"0123456789abcdef",range:NSRange(location:2,length:0)),
            .init(name: "count2 inverse",source:"0123456789abcdef",caret:10,keys:[(2,false),(38,false),(12,false)],expected:"0123456789abcdef",range:NSRange(location:10,length:0)),
            .init(name: "count reset1",source:"0123456789abcdef",caret:10,keys:[(1,false),(38,false),(3,false),(37,false)],expected:"0123456789abcdef",range:NSRange(location:6,length:0)),
            .init(name: "word left",keys:[(4,false)],range:NSRange(location:4,length:0)),
            .init(name: "word right",caret:4,keys:[(35,false)],range:NSRange(location:7,length:0)),
            .init(name: "word inverse",keys:[(4,false),(12,false)],range:NSRange(location:7,length:0)),
            .init(name: "line start",keys:[(32,false)],range:NSRange(location:0,length:0)),
            .init(name: "line end",keys:[(31,false)],range:NSRange(location:13,length:0)),
            .init(name: "shift left selection",keys:[(38,true)],range:NSRange(location:6,length:1)),
            .init(name: "shift word selection",keys:[(4,true)],range:NSRange(location:4,length:3)),
            .init(name: "shift line selection",keys:[(32,true)],range:NSRange(location:0,length:7)),
            .init(name: "selection toggle",keys:[(9,false),(38,false)],range:NSRange(location:6,length:1)),
            .init(name: "forward delete",caret:4,keys:[(14,false)],expected:"one wo three",range:NSRange(location:4,length:0)),
            .init(name: "backspace",caret:4,keys:[(15,false)],expected:"onetwo three",range:NSRange(location:3,length:0)),
            .init(name: "select all",keys:[(29,false)],range:NSRange(location:0,length:13)),
            .init(name: "paste",caret:4,keys:[(11,false)],expected:"one PASTEtwo three",range:NSRange(location:9,length:0),clipboard:"PASTE"),
            .init(name: "copy delete paste",caret:0,selectionLength:3,keys:[(8,false),(14,false),(11,false)],range:NSRange(location:3,length:0)),
            .init(name: "cut paste",caret:0,selectionLength:3,keys:[(7,false),(11,false)],range:NSRange(location:3,length:0)),
            .init(name: "editor undo",caret:4,keys:[(14,false),(6,false)],range:nil),
            .init(name: "editor redo",caret:4,keys:[(14,false),(6,false),(13,false)],expected:"one wo three",range:nil),
            .init(name: "page up",source:longText,caret:800,keys:[(45,false)],expected:longText,range:nil,pageCode:116),
            .init(name: "page down",source:longText,caret:100,keys:[(46,false)],expected:longText,range:nil,pageCode:121),
            .init(name: "exit returns ordinary typing",keys:[(5,false),(38,false)],expected:"one twoj three",range:NSRange(location:8,length:0),endsTyping:true)
        ]
        for test in cases {
            text.string = test.source
            text.setSelectedRange(NSRange(location:test.caret,length:test.selectionLength))
            text.scrollRangeToVisible(text.selectedRange())
            text.undoManager?.removeAllActions()
            if let value = test.clipboard { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(value,forType:.string) }
            events.removeAll()
            optionTap(); await pause(80)
            let beforeScroll = text.visibleRect.origin.y
            for (code,shift) in test.keys {
                if shift { fixture(56,true,(1<<17)|2); await pause(20) }
                fixture(code,true,shift ? (1<<17)|2 : 0)
                fixture(code,false,shift ? (1<<17)|2 : 0)
                await pause(110)
                if shift { fixture(56,false); await pause(30) }
            }
            await pause(200)
            let range = text.selectedRange()
            var passed = text.string == test.expected && (test.range == nil || range == test.range!)
            if let code = test.pageCode {
                let pageEvents = events.filter { ($0["keycode"] as? UInt16) == code }
                passed = passed && pageEvents.count == 2 && (text.visibleRect.origin.y != beforeScroll || range.location != test.caret)
            }
            if !test.endsTyping { optionTap() }; await pause(70)
            let detail = "\(test.name): caret=\(range.location), selection=\(range.length), textMatches=\(text.string == test.expected)"
            print("\(passed ? "PASS" : "FAIL"): \(detail)"); fflush(stdout)
            if !passed { finish("failed",detail,1); return }
        }
        // Word deletion is an explicit Option hotkey and also works outside command mode.
        for (code,caret,expected) in [(CGKeyCode(51),7,"one  three"),(CGKeyCode(117),4,"one  three")] {
            text.string="one two three";text.setSelectedRange(NSRange(location:caret,length:0));events.removeAll()
            fixture(58,true,(1<<19)|0x20);await pause(30)
            fixture(code,true,(1<<19)|0x20);fixture(code,false,(1<<19)|0x20)
            await pause(180);fixture(58,false);await pause(70)
            guard text.string == expected else {finish("failed","Option word deletion: \(text.string)",1);return}
            print("PASS: Option word deletion \(code)");fflush(stdout)
        }
        await dateTimeTest()
        finish("passed","\(cases.count + 2) native navigation/editing cases; clipboard restored",0)
    }

    func dateTimeTest() async {
        // Real capture -> shared core -> Unicode output, with command-mode repeats.
        for (key, format) in [(CGKeyCode(16), "yyyy-MM-dd"), (CGKeyCode(17), "hh:mm a")] {
            let formatter=DateFormatter(); formatter.calendar=Calendar(identifier:.gregorian)
            formatter.dateFormat=format
            text.string=""; text.setSelectedRange(NSRange(location:0,length:0)); events.removeAll()
            let before=formatter.string(from:Date())
            optionTap(); await pause(60)
            fixture(key,true); fixture(key,false); await pause(200)
            let after=formatter.string(from:Date())
            let actual=text.string
            guard actual==before || actual==after else {finish("failed","Date/time output mismatch: \(actual), expected \(before) or \(after)",1);return}
            fixture(key,true); fixture(key,false); await pause(200)
            guard text.string.hasPrefix(actual) && text.string.count==actual.count*2 else {finish("failed","Repeated date/time output failed",1);return}
            let posted=events.filter { ($0["keycode"] as? UInt16)==0 }
            guard posted.count==actual.unicodeScalars.count*4,
                  posted.allSatisfy({ ($0["tag"] as? Int64) != 0 }) else {finish("failed","Unicode event tagging/pairing failed",1);return}
            optionTap(); await pause(60)
            print("PASS: local date/time key \(key), repeat, Unicode tagging and pairing"); fflush(stdout)
        }
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        if arguments.first == "--editing-test" && !suiteFinished { finish("failed", "Receiver closed before suite completion", 1) }
        return .terminateNow
    }
    func applicationWillTerminate(_ notification: Notification) { restoreClipboard(); _=restoreCaps() }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

@main
struct ReceiverMain {
    @MainActor
    static func main() {
        let application = NSApplication.shared
        application.setActivationPolicy(.regular)
        let receiver = Receiver()
        application.delegate = receiver
        withExtendedLifetime(receiver) { application.run() }
    }
}
