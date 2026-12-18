#!/usr/bin/env swift

import AppKit
import CoreText

let assets = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let root = assets.deletingLastPathComponent().deletingLastPathComponent()
let width = 660
let height = 400

let iconCenters: [CGFloat] = [180, 480]
let iconY: CGFloat = 185
let iconSize: CGFloat = 128

let fontURL = root.appendingPathComponent(
    "assets/fonts/jetbrains-mono/JetBrainsMonoNerdFontMono-Regular.ttf")
guard let descriptors = CTFontManagerCreateFontDescriptorsFromURL(fontURL as CFURL) as? [CTFontDescriptor],
      let descriptor = descriptors.first else {
    fatalError("Cannot load bundled JetBrains Mono font: \(fontURL.path)")
}

func text(_ value: String, at x: CGFloat, _ y: CGFloat, font: NSFont, color: NSColor) {
    let string = NSAttributedString(string: value, attributes: [.font: font, .foregroundColor: color])
    let size = string.size()
    string.draw(at: NSPoint(x: x - size.width / 2, y: y - size.height / 2))
}

func bloom(_ draw: () -> Void) {
    let context = NSGraphicsContext.current!.cgContext
    context.saveGState()
    let scale = context.ctm.a
    context.setShadow(offset: .zero, blur: 18 * scale, color: NSColor(white: 1, alpha: 0.48).cgColor)
    context.beginTransparencyLayer(auxiliaryInfo: nil)
    context.setShadow(offset: .zero, blur: 5 * scale, color: NSColor(white: 1, alpha: 0.26).cgColor)
    draw()
    context.endTransparencyLayer()
    context.restoreGState()
}

func artwork() {
    let bounds = NSRect(x: 0, y: 0, width: width, height: height)
    NSGradient(starting: NSColor(white: 0.11, alpha: 1), ending: NSColor(white: 0.055, alpha: 1))!
        .draw(in: bounds, relativeCenterPosition: .zero)

    let center = CGFloat(width) / 2
    let title = CTFontCreateWithFontDescriptor(descriptor, 36, nil) as NSFont
    let instruction = CTFontCreateWithFontDescriptor(descriptor, 17, nil) as NSFont
    bloom {
        text("retty", at: center - 12, 59, font: title, color: .white)
        NSColor.white.setFill()
        NSRect(x: center + 47, y: 46, width: 18, height: 31).fill()
        text("Drag retty to Applications", at: center, 319, font: instruction, color: .white)
    }

    let arrow = NSBezierPath()
    arrow.move(to: NSPoint(x: center - 24, y: iconY))
    arrow.line(to: NSPoint(x: center + 24, y: iconY))
    arrow.move(to: NSPoint(x: center + 13, y: iconY - 11))
    arrow.line(to: NSPoint(x: center + 24, y: iconY))
    arrow.line(to: NSPoint(x: center + 13, y: iconY + 11))
    arrow.lineWidth = 2.5
    arrow.lineCapStyle = .round
    arrow.lineJoinStyle = .round
    bloom {
        NSColor(white: 0.9, alpha: 1).setStroke()
        arrow.stroke()
    }

    let bar = CTFontCreateWithFontDescriptor(descriptor, 13, nil) as NSFont
    NSColor(white: 0.22, alpha: 1).setFill()
    NSRect(x: 0, y: 372, width: width, height: 28).fill()
    bloom {
        NSColor(white: 0.45, alpha: 1).setFill()
        NSRect(x: 0, y: 372, width: 92, height: 28).fill()
        NSColor(white: 0.65, alpha: 1).setFill()
        NSRect(x: 594, y: 372, width: 66, height: 28).fill()
    }
    text("1:install", at: 46, 386, font: bar, color: .white)
    text("macOS", at: 627, 386, font: bar, color: .black)
}

func previewIcons() {
    let appIcon = NSImage(contentsOf: root.appendingPathComponent("assets/icons/256x256/retty.png"))!
    let applicationsIcon = NSImage(contentsOfFile:
        "/System/Library/CoreServices/CoreTypes.bundle/Contents/Resources/ApplicationsFolderIcon.icns")
        ?? NSWorkspace.shared.icon(forFile: "/Applications")
    for (index, icon) in [appIcon, applicationsIcon].enumerated() {
        icon.draw(in: NSRect(x: iconCenters[index] - iconSize / 2, y: iconY - iconSize / 2,
                             width: iconSize, height: iconSize),
                  from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        text(index == 0 ? "retty" : "Applications", at: iconCenters[index], 262,
             font: .systemFont(ofSize: 12, weight: .medium), color: .white)
    }
}

func render(scale: Int, to url: URL, preview: Bool = false) throws {
    let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width * scale,
        pixelsHigh: height * scale, bitsPerSample: 8, samplesPerPixel: 4,
        hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
    let context = NSGraphicsContext(bitmapImageRep: bitmap)!.cgContext
    context.translateBy(x: 0, y: CGFloat(height * scale))
    context.scaleBy(x: CGFloat(scale), y: -CGFloat(scale))
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: true)
    artwork()
    if preview { previewIcons() }
    NSGraphicsContext.restoreGraphicsState()
    bitmap.size = NSSize(width: width, height: height)
    guard let png = bitmap.representation(using: .png, properties: [:]) else {
        fatalError("PNG encoding failed")
    }
    try png.write(to: url)
    print("Rendered \(url.path) (\(width * scale) × \(height * scale))")
}

let args = Array(CommandLine.arguments.dropFirst())
if args.isEmpty {
    try render(scale: 1, to: assets.appendingPathComponent("background.png"))
    try render(scale: 2, to: assets.appendingPathComponent("background@2x.png"))
} else if args.count == 2 && args[0] == "--preview" {
    try render(scale: 2, to: URL(fileURLWithPath: args[1]), preview: true)
} else {
    fputs("Usage: swift render-background.swift [--preview output.png]\n", stderr)
    exit(1)
}
