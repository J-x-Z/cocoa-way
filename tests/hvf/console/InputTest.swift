import CoreGraphics

@main
enum InputTest {
    static let shift: UInt = 1 << 17, ctrl: UInt = 1 << 18, option: UInt = 1 << 19, command: UInt = 1 << 20
    static let image = CGRect(x: 20, y: 10, width: 200, height: 100)
    static let center = CGPoint(x: 120, y: 60)

    static func main() {
        keyboard()
        physicalKeyboard()
        pointer()
        print("BridgeInput: stock and physical keyboard, pointer and focus tests passed")
    }

    static func keyboard() {
        var input = BridgeInput()
        precondition(input.key(13, down: true, flags: shift).isEmpty)
        precondition(input.flagsChanged(ctrl).isEmpty)
        precondition(input.setActive(true).isEmpty)
        precondition(input.key(.max, down: true, flags: command).isEmpty)
        precondition(input.key(57, down: true).isEmpty) // Caps Lock has no probe token
        precondition(input.key(13, down: true, isRepeat: true).isEmpty)
        precondition(input.key(13, down: true) == ["KEY text-hex:77"])
        precondition(input.key(13, down: true).isEmpty)
        precondition(input.key(0, down: true) == ["KEY text-hex:61"])
        precondition(input.key(1, down: true) == ["KEY text-hex:73"])
        precondition(input.key(2, down: true) == ["KEY text-hex:64"])
        precondition(input.pressedUsages == [0x1a, 0x04, 0x16, 0x07])
        precondition(input.key(0, down: false).isEmpty)
        precondition(input.key(0, down: true) == ["KEY text-hex:61"])
        precondition(input.pressedUsages == [0x1a, 0x16, 0x07, 0x04])
        precondition(input.setActive(false).isEmpty) // taps are already released
        precondition(input.pressedUsages.isEmpty)

        precondition(input.setActive(true).isEmpty)
        precondition(input.key(126, down: true, flags: shift) == ["KEY down:shift", "KEY down:up"])
        precondition(input.key(49, down: true) == ["KEY down:space"])
        precondition(input.flagsChanged(shift | ctrl) == ["KEY down:ctrl"])
        precondition(input.key(8, down: true, flags: ctrl | shift) == ["KEY text-hex:63"])
        precondition(input.key(8, down: false).isEmpty)
        precondition(input.flagsChanged(ctrl) == ["KEY up:shift"])
        precondition(input.key(126, down: false) == ["KEY up:up"])
        precondition(input.key(126, down: false).isEmpty)
        precondition(input.key(125, down: true) == ["KEY down:down"])
        precondition(input.pressedUsages == [0x2c, 0xe0, 0x51])
        precondition(input.setActive(false) == ["KEY up:down", "KEY up:ctrl", "KEY up:space"])
        precondition(input.setActive(false).isEmpty)
        precondition(input.key(49, down: false, flags: ctrl).isEmpty)

        precondition(input.setActive(true).isEmpty)
        precondition(input.key(49, down: false, flags: command).isEmpty)
        precondition(input.pressedUsages.isEmpty)
        precondition(input.flagsChanged(command | option | 1 << 23) == ["KEY down:win", "KEY down:alt"])
        precondition(input.key(36, down: true) == ["KEY down:enter"])
        precondition(input.key(76, down: true).isEmpty)
        precondition(input.key(76, down: false).isEmpty)
        precondition(input.key(111, down: true) == ["KEY down:f12"])
        precondition(input.key(123, down: true) == ["KEY down:left"])
        precondition(input.key(124, down: true) == ["KEY down:right"])
        precondition(input.key(53, down: true).isEmpty)
        precondition(input.pressedUsages == [0xe3, 0xe2, 0x28, 0x45, 0x50, 0x4f])
        precondition(input.key(36, down: false) == ["KEY up:enter"])
        precondition(input.key(53, down: true) == ["KEY down:esc"])
        precondition(input.setActive(false) == ["KEY up:esc", "KEY up:right", "KEY up:left",
                                                "KEY up:f12", "KEY up:alt", "KEY up:win"])
    }

    static func physicalKeyboard() {
        var input = BridgeInput(physicalKeys: true)
        precondition(input.key(13, down: true, flags: shift).isEmpty)
        precondition(input.setActive(true).isEmpty)
        precondition(input.key(.max, down: true, flags: shift).isEmpty)
        precondition(input.key(13, down: true) == ["KEY down:hid-1a"])
        precondition(input.key(13, down: true, isRepeat: true).isEmpty)
        precondition(input.key(13, down: true).isEmpty)
        precondition(input.key(0, down: true, flags: shift) == ["KEY down:shift", "KEY down:hid-04"])
        precondition(input.key(1, down: true) == ["KEY down:hid-16"])
        precondition(input.key(2, down: true) == ["KEY down:hid-07"])
        precondition(input.pressedUsages == [0x1a, 0xe1, 0x04, 0x16, 0x07])
        precondition(input.key(0, down: false) == ["KEY up:hid-04"])
        precondition(input.key(0, down: false).isEmpty)
        precondition(input.flagsChanged(0) == ["KEY up:shift"])
        precondition(input.pressedUsages == [0x1a, 0x16, 0x07])
        precondition(input.setActive(false) == ["KEY up:hid-07", "KEY up:hid-16", "KEY up:hid-1a"])
        precondition(input.setActive(false).isEmpty && input.pressedUsages.isEmpty)

        precondition(input.setActive(true).isEmpty)
        precondition(input.key(18, down: true, flags: shift) == ["KEY down:shift", "KEY down:hid-1e"])
        precondition(input.key(29, down: true) == ["KEY down:hid-27"])
        precondition(input.key(27, down: true) == ["KEY down:hid-2d"])
        precondition(input.key(44, down: true) == ["KEY down:hid-38"])
        precondition(input.key(49, down: true) == ["KEY down:space"])
        precondition(input.key(13, down: true).isEmpty)
        precondition(input.key(13, down: false).isEmpty)
        precondition(input.key(29, down: false) == ["KEY up:hid-27"])
        precondition(input.key(13, down: true) == ["KEY down:hid-1a"])
        precondition(input.setActive(false) == ["KEY up:hid-1a", "KEY up:space", "KEY up:hid-38",
                                                "KEY up:hid-2d", "KEY up:hid-1e", "KEY up:shift"])
    }

    static func pointer() {
        var input = BridgeInput()
        let corner = CGPoint(x: 20, y: 10)
        let invalid = CGPoint(x: CGFloat.nan, y: 0)
        precondition(input.pointer(.down(0), at: center, in: image).isEmpty)
        precondition(input.setActive(true).isEmpty)
        precondition(input.pointer(.down(2), at: center, in: image, flags: shift).isEmpty)
        precondition(input.pointer(.down(0), at: .zero, in: image).isEmpty)
        precondition(input.pointer(.move, at: invalid, in: image).isEmpty)
        precondition(input.pointer(.move, at: center, in: .zero).isEmpty)
        precondition(input.pointer(.move, at: corner, in: image, flipped: true) == ["POINTER move:0x0"])
        precondition(input.pointer(.down(0), at: corner, in: image) == ["POINTER press:0x32767"])
        precondition(input.pointer(.up(0), at: corner, in: image) == ["POINTER release:0x32767"])
        precondition(input.pointer(.up(0), at: center, in: image).isEmpty)
        precondition(input.pointer(.scroll(0), at: center, in: image).isEmpty)
        precondition(input.pointer(.scroll(.min), at: center, in: image) == ["POINTER scroll:-127@16384x16384"])
        precondition(input.pointer(.scroll(.max), at: center, in: image) == ["POINTER scroll:127@16384x16384"])
        precondition(input.pointer(.down(1), at: center, in: image, flags: ctrl) ==
                     ["KEY down:ctrl", "POINTER right-press:16384x16384"])
        precondition(input.pointer(.down(0), at: center, in: image).isEmpty)
        precondition(input.pointer(.up(0), at: center, in: image).isEmpty)
        precondition(input.pointer(.move, at: CGPoint(x: 300, y: 150), in: image) == ["POINTER move:32767x0"])
        precondition(input.pointer(.up(1), at: invalid, in: .zero) == ["POINTER release:32767x0"])
        precondition(input.pointer(.down(0), at: center, in: image) == ["POINTER press:16384x16384"])
        precondition(input.pointer(.move, at: corner, in: image) == ["POINTER move:0x32767"])
        precondition(input.setActive(false) == ["POINTER release:0x32767", "KEY up:ctrl"])
        precondition(input.pointer(.scroll(1), at: center, in: image).isEmpty)
        precondition(input.setActive(true).isEmpty)
        precondition(input.pointer(.up(0), at: center, in: image).isEmpty)
    }
}
