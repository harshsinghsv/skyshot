// A harmless window for the end-to-end check to operate, on a Mac.
import AppKit

let app = NSApplication.shared
app.setActivationPolicy(.regular)

let window = NSWindow(
    contentRect: NSRect(x: 0, y: 0, width: 620, height: 380), styleMask: [.titled, .closable], backing: .buffered, defer: false)
window.title = "SkyShot Test Target"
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

class Presser: NSObject {
    @objc func pressed(_ b: NSButton) {
        if b.title != "Nothing" {
            status.stringValue = "Status: \(b.title) \(name.stringValue)"
            window.title = "SkyShot Test Target - \(b.title)"
        }
    }
}
let presser = Presser()
for (i, title) in ["Greet", "Delete", "Nothing"].enumerated() {
    let b = NSButton(title: title, target: presser, action: #selector(Presser.pressed(_:)))
    b.frame = NSRect(x: 20 + 140 * i, y: 100, width: 120, height: 32)
    view.addSubview(b)
}

window.center()
window.makeKeyAndOrderFront(nil)
app.activate(ignoringOtherApps: true)
app.run()
