// A harmless window for the end-to-end check to operate, on a Mac.
import AppKit

let app = NSApplication.shared
app.setActivationPolicy(.regular)

// On a Mac, Cmd+A works only because the Edit menu has it.
let menu = NSMenu()
for title in ["App", "Edit"] {
    let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
    item.submenu = NSMenu(title: title)
    menu.addItem(item)
}
menu.items[1].submenu!.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
app.mainMenu = menu

let window = NSWindow(
    contentRect: NSRect(x: 0, y: 0, width: 620, height: 520), styleMask: [.titled, .closable], backing: .buffered, defer: false)
window.title = ProcessInfo.processInfo.environment["TARGET_TITLE"] ?? "SkyShot Test Target"
let view = window.contentView!

let name = NSTextField(frame: NSRect(x: 20, y: 220, width: 540, height: 120))
name.setAccessibilityLabel("Name")
view.addSubview(name)

let secret = NSSecureTextField(frame: NSRect(x: 20, y: 170, width: 250, height: 24))
secret.setAccessibilityLabel("Secret")
view.addSubview(secret)

let status = NSTextField(labelWithString: "Status: idle")
status.frame = NSRect(x: 20, y: 40, width: 540, height: 24)
view.addSubview(status)

// "More" brings up a field and a button a moment later, like a dialog that takes time to open.
let city = NSTextField(frame: NSRect(x: 20, y: 70, width: 250, height: 24))
city.setAccessibilityLabel("City")
let save = NSButton(title: "Save", target: nil, action: nil)
save.frame = NSRect(x: 300, y: 66, width: 120, height: 32)

class Presser: NSObject {
    @objc func more(_ b: NSButton) {
        status.stringValue = "Status: opening"
        city.removeFromSuperview()
        save.removeFromSuperview()
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
            city.stringValue = ""
            view.addSubview(city)
            view.addSubview(save)
        }
    }
    @objc func saved(_ b: NSButton) { status.stringValue = "Status: Saved \(city.stringValue)" }
    @objc func pressed(_ b: NSButton) {
        if b.title != "Nothing" {
            status.stringValue = "Status: \(b.title) \(name.stringValue)"
            window.title = "SkyShot Test Target - \(b.title)"
        } else {
            // It brings up a button a moment later that can be read but not seen.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) {
                let sign = NSButton(title: "Late sign", target: nil, action: nil)
                sign.isTransparent = true
                sign.frame = NSRect(x: 440, y: 66, width: 120, height: 32)
                view.addSubview(sign)
            }
        }
    }
}
let presser = Presser()
for (i, title) in ["Greet", "Delete", "Nothing"].enumerated() {
    let b = NSButton(title: title, target: presser, action: #selector(Presser.pressed(_:)))
    b.frame = NSRect(x: 20 + 140 * i, y: 100, width: 120, height: 32)
    view.addSubview(b)
}

save.target = presser
save.action = #selector(Presser.saved(_:))
let more = NSButton(title: "More", target: presser, action: #selector(Presser.more(_:)))
more.frame = NSRect(x: 440, y: 100, width: 120, height: 32)
view.addSubview(more)

// A table, to see that its rows are read whole.
class Marks: NSObject, NSTableViewDataSource, NSTableViewDelegate {
    let rows = [["Ana Torres", "B", "10"], ["Ben Okoro", "B", "9"], ["Dana Popescu", "D", "7"]]
    func numberOfRows(in t: NSTableView) -> Int { rows.count }
    func tableView(_ t: NSTableView, viewFor c: NSTableColumn?, row: Int) -> NSView? {
        NSTextField(labelWithString: rows[row][Int(c!.identifier.rawValue)!])
    }
}
let marks = Marks()
let table = NSTableView()
for (i, title) in ["Student", "Answer", "Grade"].enumerated() {
    let c = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("\(i)"))
    c.title = title
    c.width = 150
    table.addTableColumn(c)
}
table.dataSource = marks
table.delegate = marks
let scroll = NSScrollView(frame: NSRect(x: 20, y: 360, width: 540, height: 140))
scroll.documentView = table
view.addSubview(scroll)

window.center()
window.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)
app.run()
