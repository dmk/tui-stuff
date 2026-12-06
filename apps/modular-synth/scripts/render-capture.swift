// Render exported terminal cells with native fonts and seamless block/line glyphs.
// swift -module-cache-path /tmp/synth-swift-cache scripts/render-capture.swift input.svg output.png
import AppKit
import CoreText
import Foundation

enum Mark {
    case rect(CGFloat, CGFloat, CGFloat, CGFloat, String)
    case text(CGFloat, CGFloat, String, String)
    case path(String, String, CGFloat)
}
final class Capture: NSObject, XMLParserDelegate {
    var width = 0, height = 0
    var marks: [Mark] = []
    var textAttributes: [String: String]?
    var text = ""
    func parser(_ parser: XMLParser, didStartElement name: String, namespaceURI: String?, qualifiedName: String?, attributes a: [String: String]) {
        func n(_ key: String) -> CGFloat { CGFloat(Double(a[key] ?? "0") ?? 0) }
        switch name {
        case "svg": width = Int(n("width")); height = Int(n("height"))
        case "rect":
            let w = a["width"] == "100%" ? CGFloat(width) : n("width")
            let h = a["height"] == "100%" ? CGFloat(height) : n("height")
            marks.append(.rect(n("x"), n("y"), w, h, a["fill"] ?? "#121417"))
        case "path": marks.append(.path(a["d"] ?? "", a["stroke"] ?? "#dedede", n("stroke-width")))
        case "text": textAttributes = a; text = ""
        default: break
        }
    }
    func parser(_ parser: XMLParser, foundCharacters string: String) { if textAttributes != nil { text += string } }
    func parser(_ parser: XMLParser, didEndElement name: String, namespaceURI: String?, qualifiedName: String?) {
        if name == "text", let a = textAttributes {
            marks.append(.text(CGFloat(Double(a["x"] ?? "0") ?? 0), CGFloat(Double(a["y"] ?? "0") ?? 0), text, a["fill"] ?? "#dedede"))
            textAttributes = nil
        }
    }
}
func color(_ hex: String) -> NSColor {
    let n = UInt32(hex.dropFirst(), radix: 16) ?? 0
    return NSColor(srgbRed: CGFloat((n >> 16) & 255) / 255, green: CGFloat((n >> 8) & 255) / 255, blue: CGFloat(n & 255) / 255, alpha: 1)
}
guard CommandLine.arguments.count == 3 else { fatalError("usage: render-capture.swift input.svg output.png") }
let capture = Capture()
let parser = XMLParser(data: try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1])))
parser.delegate = capture
guard parser.parse(), capture.width > 0, capture.height > 0 else { fatalError("invalid capture") }
let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: capture.width, pixelsHigh: capture.height,
    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
let context = NSGraphicsContext.current!.cgContext
let font = NSFont(name: "Menlo-Regular", size: 15) ?? NSFont.monospacedSystemFont(ofSize: 15, weight: .regular)
for mark in capture.marks {
    switch mark {
    case let .rect(x, y, w, h, fill):
        context.setShouldAntialias(false)
        context.setFillColor(color(fill).cgColor)
        context.fill(CGRect(x: x, y: CGFloat(capture.height) - y - h, width: w, height: h))
    case let .text(x, y, text, fill):
        context.saveGState()
        context.setShouldAntialias(true)
        context.translateBy(x: x, y: CGFloat(capture.height) - y)
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: color(fill)]))
        // Terminals place every glyph on the cell grid, regardless of fallback font advances.
        let advance = CTLineGetTypographicBounds(line, nil, nil, nil)
        if advance > 0 { context.scaleBy(x: 10 / CGFloat(advance), y: 1) }
        context.textPosition = .zero
        CTLineDraw(line, context)
        context.restoreGState()
    case let .path(data, stroke, width):
        context.setShouldAntialias(true)
        let path = NSBezierPath()
        let tokens = data.split(separator: " ").map(String.init)
        var i = 0
        func point() -> NSPoint {
            let x = CGFloat(Double(tokens[i])!), y = CGFloat(Double(tokens[i + 1])!); i += 2
            return NSPoint(x: x, y: CGFloat(capture.height) - y)
        }
        while i < tokens.count {
            let command = tokens[i]; i += 1
            if command == "M" { path.move(to: point()) }
            else if command == "L" { path.line(to: point()) }
            else if command == "Q" {
                let start = path.currentPoint, control = point(), end = point()
                path.curve(to: end,
                    controlPoint1: NSPoint(x: start.x + (control.x-start.x)*2/3, y: start.y + (control.y-start.y)*2/3),
                    controlPoint2: NSPoint(x: end.x + (control.x-end.x)*2/3, y: end.y + (control.y-end.y)*2/3))
            } else { fatalError("unsupported path command") }
        }
        color(stroke).setStroke(); path.lineWidth = width; path.lineCapStyle = .round; path.lineJoinStyle = .round; path.stroke()
    }
}
NSGraphicsContext.restoreGraphicsState()
try bitmap.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: CommandLine.arguments[2]))
