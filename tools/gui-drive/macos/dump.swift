// Read only the portable instance's windows, including sheets. Never activate it.
import ApplicationServices
import Foundation

guard CommandLine.arguments.count == 2, let pid = pid_t(CommandLine.arguments[1]), pid > 0 else {
    fatalError("usage: swift dump.swift PID")
}
guard AXIsProcessTrusted() else {
    FileHandle.standardError.write(Data("Accessibility permission is required for the driver.\n".utf8))
    exit(1)
}

func attribute(_ element: AXUIElement, _ key: String) -> CFTypeRef? {
    var result: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, key as CFString, &result) == .success else { return nil }
    return result
}

func dumpElement(_ element: AXUIElement, depth: Int) {
    func text(_ key: String) -> String { attribute(element, key) as? String ?? "" }
    let role = text("AXRole")
    let name = [text("AXTitle"), text("AXDescription"), text("AXPlaceholderValue")]
        .first { !$0.isEmpty } ?? ""
    var settable = DarwinBoolean(false)
    AXUIElementIsAttributeSettable(element, kAXFocusedAttribute as CFString, &settable)
    let focused = attribute(element, "AXFocused") as? Bool ?? false
    var flags = [String]()
    if focused { flags.append("focused") }
    if focused || settable.boolValue {
        flags.append("focusable")
        if name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { flags.append("UNNAMED") }
    }
    var value = ""
    if text("AXSubrole") == "AXSecureTextField" {
        value = "[protected]"
    } else if let raw = attribute(element, "AXValue") {
        if let string = raw as? String { value = String(string.prefix(200)) }
        else if let number = raw as? NSNumber { value = number.stringValue }
    }
    print(String(repeating: "  ", count: depth) + "\(role) \(name.debugDescription) [\(flags.joined(separator: ","))] = \(value.debugDescription)")
    if depth < 60 {
        for child in attribute(element, "AXChildren") as? [AXUIElement] ?? [] {
            dumpElement(child, depth: depth + 1)
        }
    }
}

let app = AXUIElementCreateApplication(pid)
guard let windows = attribute(app, "AXWindows") as? [AXUIElement], !windows.isEmpty else {
    FileHandle.standardError.write(Data("No accessible windows for that instance.\n".utf8))
    exit(1)
}
for window in windows { dumpElement(window, depth: 0) }
