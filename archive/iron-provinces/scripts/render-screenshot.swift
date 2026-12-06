// macOS helper: render the screenshot example's JSON with native terminal fonts.
// swift -module-cache-path /tmp/iron-swift-cache scripts/render-screenshot.swift input.json output.png
import AppKit

struct Cell: Decodable { let x: Int; let y: Int; let ch: String; let fg: String; let bg: String }
struct Screen: Decodable { let width: Int; let height: Int; let cells: [Cell] }
func color(_ hex: String) -> NSColor {
    let value = UInt32(hex.dropFirst(), radix: 16) ?? 0
    return NSColor(srgbRed: CGFloat((value >> 16) & 255) / 255, green: CGFloat((value >> 8) & 255) / 255, blue: CGFloat(value & 255) / 255, alpha: 1)
}
let screen = try JSONDecoder().decode(Screen.self, from: Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1])))
let width = screen.width * 9 + 32, height = screen.height * 18 + 32
let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: image)
color("#0c121a").setFill()
NSRect(x: 0, y: 0, width: width, height: height).fill()
for cell in screen.cells {
    color(cell.bg).setFill()
    NSRect(x: cell.x * 9 + 16, y: height - 16 - (cell.y + 1) * 18, width: 9, height: 18).fill()
}
let font = NSFont(name: "Menlo-Regular", size: 14) ?? NSFont.monospacedSystemFont(ofSize: 14, weight: .regular)
for cell in screen.cells where cell.ch != " " {
    let point = NSPoint(x: cell.x * 9 + 16, y: height - 16 - (cell.y + 1) * 18 + 1)
    (cell.ch as NSString).draw(at: point, withAttributes: [.font: font, .foregroundColor: color(cell.fg)])
}
NSGraphicsContext.restoreGraphicsState()
try image.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: CommandLine.arguments[2]))
