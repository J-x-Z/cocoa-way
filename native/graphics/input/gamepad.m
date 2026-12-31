#import <AppKit/AppKit.h>
#import <GameController/GameController.h>
#include <dispatch/dispatch.h>
#include <errno.h>
#include <fcntl.h>
#include <math.h>
#include <stdatomic.h>
#include <stdint.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

#include "gamepad.h"

enum { PacketBytes = CW_PAD_BYTES, PacketCount = 64 };

static uint32_t axis(float value)
{
    if (!isfinite(value)) return 0;
    return (uint32_t)(int32_t)lroundf(fminf(1, fmaxf(-1, value)) * 32767);
}

static uint32_t trigger(float value)
{
    if (!isfinite(value)) return 0;
    return (uint32_t)lroundf(fminf(1, fmaxf(0, value)) * 255);
}

static uint32_t buttons(GCExtendedGamepad *p)
{
    GCControllerDirectionPad *d = p.dpad;
    uint32_t bits = 0;
    if (d.up.isPressed != d.down.isPressed) bits |= d.up.isPressed ? 1 : 2;
    if (d.left.isPressed != d.right.isPressed) bits |= d.left.isPressed ? 4 : 8;
    if (p.buttonMenu.isPressed) bits |= 0x10;
    if (p.buttonOptions.isPressed) bits |= 0x20;
    if (p.leftThumbstickButton.isPressed) bits |= 0x40;
    if (p.rightThumbstickButton.isPressed) bits |= 0x80;
    if (p.leftShoulder.isPressed) bits |= 0x100;
    if (p.rightShoulder.isPressed) bits |= 0x200;
    if (p.buttonA.isPressed) bits |= 0x1000;
    if (p.buttonB.isPressed) bits |= 0x2000;
    if (p.buttonX.isPressed) bits |= 0x4000;
    if (p.buttonY.isPressed) bits |= 0x8000;
    return bits;
}

typedef struct { uint32_t words[8]; } CWPadSample;

static CWPadSample snapshot(GCExtendedGamepad *p)
{
    return (CWPadSample){{
        1, buttons(p), trigger(p.leftTrigger.value), trigger(p.rightTrigger.value),
        axis(p.leftThumbstick.xAxis.value), axis(p.leftThumbstick.yAxis.value),
        axis(p.rightThumbstick.xAxis.value), axis(p.rightThumbstick.yAxis.value)
    }};
}

// View::create sets the layer on winit's raw ns_view, which can be inside
// an AppKit content view rather than the content view itself.
static NSView *metalView(NSView *root, Class metal)
{
    if (!root || root.isHidden) return nil;
    if ([root.layer isKindOfClass:metal]) return root;
    for (NSView *child in root.subviews) {
        NSView *match = metalView(child, metal);
        if (match) return match;
    }
    return nil;
}

// AppKit, binding changes and socket writes belong to the main queue.
// Neither the menu nor a callback owns this token.
@interface CWViewerPad : NSObject {
    int _fd;
    uint32_t _serial, _last[8];
    uint8_t _packets[PacketCount][PacketBytes];
    size_t _head, _count, _offset;
    dispatch_source_t _writer;
    BOOL _armed;

    NSMenuItem *_menu, *_toggle, *_status;
    BOOL _zh;
    __weak NSWindow *_window;
    __weak NSView *_surface;
    NSMutableArray *_observers;
    GCController *_controller;
    GCExtendedGamepad *_profile;
    GCExtendedGamepadValueChangedHandler _handler;
    dispatch_block_t _retire;
    dispatch_semaphore_t _slots;
    uint64_t _binding;
}
- (instancetype)initWithSocket:(int)fd;
- (void)finish;
@end

@implementation CWViewerPad

- (void)updateStatus
{
    if (!_status) return;
    NSString *text;
    if (_fd < 0) text = _zh ? @"输入通道异常" : @"Input channel error";
    else if (_toggle.state != NSControlStateValueOn) text = _zh ? @"已关闭" : @"Off";
    else if (!_window) text = _zh ? @"等待游戏窗口获得焦点" : @"Waiting for game window focus";
    else if (!_profile) text = _zh ? @"暂无可用的兼容手柄" : @"No compatible gamepad available";
    else text = _zh ? @"Mac 正在转发输入" : @"Forwarding input on Mac";
    if (![_status.title isEqualToString:text]) _status.title = text;
}

- (void)disconnect
{
    int fd = _fd;
    if (fd < 0) return;
    _fd = -1;
    if (_writer) {
        // Signal EOF now, even if the main run loop has just exited. Dispatch
        // owns the descriptor until its final readiness callback has retired.
        shutdown(fd, SHUT_RDWR);
        dispatch_source_cancel(_writer);
        if (!_armed) dispatch_resume(_writer);
        _writer = nil;
    } else {
        close(fd);
    }
    [NSNotificationCenter.defaultCenter removeObserver:self];
    _toggle.enabled = NO;
    _toggle.state = NSControlStateValueOff;
    _toggle.target = nil;
    [self setFocusWindow:nil];
}

- (void)drain
{
    if (_fd < 0) return;
    while (_count) {
        ssize_t n = send(_fd, _packets[_head] + _offset, PacketBytes - _offset, 0);
        if (n > 0) {
            _offset += (size_t)n;
            if (_offset == PacketBytes) {
                _offset = 0;
                _head = (_head + 1) % PacketCount;
                --_count;
            }
            continue;
        }
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
            if (!_writer) {
                int fd = _fd;
                _writer = dispatch_source_create(DISPATCH_SOURCE_TYPE_WRITE, fd, 0,
                                                 dispatch_get_main_queue());
                if (!_writer) { [self disconnect]; return; }
                __weak CWViewerPad *owner = self;
                dispatch_source_set_event_handler(_writer, ^{ [owner drain]; });
                dispatch_source_set_cancel_handler(_writer, ^{ close(fd); });
            }
            if (!_armed) {
                _armed = YES;
                dispatch_resume(_writer);
            }
            return;
        }
        [self disconnect];
        return;
    }
    if (_serial == UINT32_MAX) {
        [self disconnect];
    } else if (_armed) {
        dispatch_suspend(_writer);
        _armed = NO;
    }
}

- (void)enqueue:(const uint32_t *)words
{
    // Only suppress consecutive identical states, never replace a queued edge.
    if (_fd < 0 || _serial == UINT32_MAX || !memcmp(_last, words, sizeof(_last))) return;
    uint8_t *dst = _packets[(_head + _count) % PacketCount];
    if (_count == PacketCount || cw_pad_encode_v1(words, _serial + 1, dst, PacketBytes) != 1) {
        [self disconnect];
        return;
    }
    ++_serial;
    memcpy(_last, words, sizeof(_last));
    if (++_count == 1) [self drain];
}

- (void)releaseController
{
    ++_binding;
    if (_retire) _retire();
    _retire = nil;
    // The device may already have lost its profile by the disconnect notice.
    if (_handler && _profile.valueChangedHandler == _handler) _profile.valueChangedHandler = nil;
    _handler = nil;
    _profile = nil;
    _controller = nil;
    [self enqueue:(uint32_t[8]){0}];
}

- (NSWindow *)gameWindow
{
    if (_fd < 0 || _toggle.state != NSControlStateValueOn || !NSApp.isActive) return nil;
    NSWindow *w = NSApp.keyWindow;
    if (!w.isKeyWindow || !w.isVisible || w.isMiniaturized || w.ignoresMouseEvents ||
        w.attachedSheet || w.sheetParent || [w isKindOfClass:NSPanel.class] ||
        ![w.title hasPrefix:@"Cocoa-Way | "]) return nil;
    Class metal = NSClassFromString(@"CAMetalLayer");
    NSView *view = _surface;
    if (view.window != w || view.isHiddenOrHasHiddenAncestor || ![view.layer isKindOfClass:metal])
        _surface = metalView(w.contentView, metal);
    return _surface.window == w ? w : nil;
}

- (void)sample:(CWPadSample)state binding:(uint64_t)binding
{
    if (binding != _binding || !_profile) return;
    NSWindow *w = [self gameWindow];
    if (!w || w != _window) { [self setFocusWindow:nil]; return; }
    [self enqueue:state.words];
}

- (BOOL)bind:(GCController *)controller
{
    if (!_window || _window != [self gameWindow]) return NO;
    GCExtendedGamepad *p = controller.extendedGamepad;
    if (!p) return NO;
    if (controller == _controller && p == _profile && p.valueChangedHandler == _handler) return YES;
    if (p.valueChangedHandler) return NO;
    [self releaseController];
    if (_fd < 0 || _serial == UINT32_MAX) return NO;
    _controller = controller;
    _profile = p;
    uint64_t binding = _binding;
    __weak CWViewerPad *owner = self;
    // Don't change the controller's handlerQueue. Snapshot each edge where
    // delivered, and bound outstanding hops to AppKit just like socket writes.
    dispatch_semaphore_t slots = _slots;
    __block atomic_bool accepting = true;
    _retire = ^{ atomic_store(&accepting, false); };
    _handler = ^(GCExtendedGamepad *pad, GCControllerElement *element) {
        (void)element;
        if (!atomic_load(&accepting)) return;
        if (NSThread.isMainThread) {
            [owner sample:snapshot(pad) binding:binding];
        } else if (dispatch_semaphore_wait(slots, DISPATCH_TIME_NOW) == 0) {
            CWPadSample state = snapshot(pad);
            dispatch_async(dispatch_get_main_queue(), ^{
                dispatch_semaphore_signal(slots);
                if (atomic_load(&accepting)) [owner sample:state binding:binding];
            });
        } else if (atomic_exchange(&accepting, false)) {
            dispatch_async(dispatch_get_main_queue(), ^{
                CWViewerPad *session = owner;
                if (session && session->_binding == binding) [session disconnect];
            });
        }
    };
    p.valueChangedHandler = _handler;
    [self sample:snapshot(p) binding:binding];
    return YES;
}

- (void)selectController:(NSNotification *)note
{
    if (!_window || _window != [self gameWindow]) { [self setFocusWindow:nil]; return; }
    GCController *removed = nil;
    if ([note.name isEqual:GCControllerDidDisconnectNotification]) {
        removed = note.object;
        if (removed != _controller) return;
        [self releaseController];
    } else if ([note.name isEqual:GCControllerDidBecomeCurrentNotification] ||
               (!_controller && [note.name isEqual:GCControllerDidConnectNotification])) {
        // An incompatible current device need not displace a usable gamepad.
        [self bind:note.object];
    }
    if (!_controller && _fd >= 0) {
        GCController *current = GCController.current;
        if (current != removed) [self bind:current];
        if (!_controller && _fd >= 0) {
            for (GCController *candidate in GCController.controllers)
                if (candidate != removed && [self bind:candidate]) break;
        }
    }
    [self updateStatus];
}

- (void)setFocusWindow:(NSWindow *)window
{
    if (_observers && window && window == _window) return;
    _window = nil;
    for (id observer in _observers)
        [NSNotificationCenter.defaultCenter removeObserver:observer];
    _observers = nil;
    [self releaseController];
    if (!window || _fd < 0) {
        _surface = nil;
        [self updateStatus];
        return;
    }
    _window = window;
    _observers = [NSMutableArray array];
    __weak NSArray *scope = _observers;
    __weak CWViewerPad *owner = self;
    for (NSString *name in @[GCControllerDidConnectNotification, GCControllerDidDisconnectNotification,
                             GCControllerDidBecomeCurrentNotification]) {
        id observer = [NSNotificationCenter.defaultCenter addObserverForName:name object:nil
            queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *event) {
                // A notification may already be enqueued when focus changes.
                CWViewerPad *pad = owner;
                if (pad && pad->_observers && pad->_observers == scope)
                    [pad selectController:event];
            }];
        [_observers addObject:observer];
    }
    [self selectController:nil];
}

- (void)focus:(NSNotification *)note
{
    if (_toggle.state != NSControlStateValueOn || _fd < 0) return;
    NSWindow *window = [self gameWindow];
    [self setFocusWindow:window];
    if (!window && note) {
        // A key notification can precede completion of orderFront. Recheck
        // once after this AppKit event, never accept the notification alone.
        uint64_t binding = _binding;
        id target = note.object;
        __weak CWViewerPad *owner = self;
        dispatch_async(dispatch_get_main_queue(), ^{
            CWViewerPad *pad = owner;
            if (pad && pad->_binding == binding && (target == NSApp || target == NSApp.keyWindow))
                [pad focus:nil];
        });
    }
}

- (void)lost:(NSNotification *)note
{
    if (_toggle.state != NSControlStateValueOn) return;
    if (note.object == NSApp || note.object == _window) [self setFocusWindow:nil];
}

- (void)toggle:(NSMenuItem *)item
{
    if (_fd < 0 || item != _toggle || !item.isEnabled) return;
    item.state = item.state == NSControlStateValueOn ? NSControlStateValueOff : NSControlStateValueOn;
    if (item.state == NSControlStateValueOn) [self focus:nil];
    else [self setFocusWindow:nil];
}

- (instancetype)initWithSocket:(int)fd
{
    if (!(self = [super init])) return nil;
    _fd = fd;
    _slots = dispatch_semaphore_create(PacketCount);
    _zh = [NSLocale.preferredLanguages.firstObject hasPrefix:@"zh"];
    NSString *title = _zh ? @"手柄" : @"Gamepad";
    _menu = [[NSMenuItem alloc] initWithTitle:title action:nil keyEquivalent:@""];
    _menu.submenu = [[NSMenu alloc] initWithTitle:title];
    _menu.submenu.autoenablesItems = NO;
    _toggle = [[NSMenuItem alloc] initWithTitle:_zh ? @"连接手柄" : @"Connect Gamepad"
                                         action:@selector(toggle:) keyEquivalent:@""];
    _toggle.state = NSControlStateValueOff;
    _toggle.toolTip = _zh ? @"允许在游戏窗口获得焦点时转发手柄输入" :
                           @"Allow gamepad input while the game window has focus";
    _toggle.target = self;
    [_menu.submenu addItem:_toggle];
    _status = [[NSMenuItem alloc] initWithTitle:@"" action:nil keyEquivalent:@""];
    _status.enabled = NO;
    [self updateStatus];
    [_menu.submenu addItem:_status];
    [NSApp.mainMenu addItem:_menu];

    NSNotificationCenter *nc = NSNotificationCenter.defaultCenter;
    [nc addObserver:self selector:@selector(focus:) name:NSApplicationDidBecomeActiveNotification object:NSApp];
    [nc addObserver:self selector:@selector(lost:) name:NSApplicationWillResignActiveNotification object:NSApp];
    [nc addObserver:self selector:@selector(focus:) name:NSWindowDidBecomeKeyNotification object:nil];
    [nc addObserver:self selector:@selector(lost:) name:NSWindowDidResignKeyNotification object:nil];
    [nc addObserver:self selector:@selector(lost:) name:NSWindowWillCloseNotification object:nil];
    [nc addObserver:self selector:@selector(lost:) name:NSWindowWillBeginSheetNotification object:nil];
    [nc addObserver:self selector:@selector(focus:) name:NSWindowDidEndSheetNotification object:nil];
    return self;
}

- (void)finish
{
    [_menu.menu removeItem:_menu];
    _status = nil;
    [self setFocusWindow:nil];
    [self disconnect];
}
@end

void *cw_pad_open(int fd)
{
    if (fd < 0) return NULL;
    @autoreleasepool {
        int flags = fcntl(fd, F_GETFL), type = 0, yes = 1;
        struct sockaddr_storage peer = {0};
        socklen_t size = sizeof(peer), len = sizeof(type);
        if (NSThread.isMainThread && NSApp.mainMenu.numberOfItems && flags >= 0 &&
            getpeername(fd, (struct sockaddr *)&peer, &size) == 0 && peer.ss_family == AF_UNIX &&
            getsockopt(fd, SOL_SOCKET, SO_TYPE, &type, &len) == 0 && type == SOCK_STREAM &&
            setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &yes, sizeof(yes)) == 0 &&
            fcntl(fd, F_SETFD, FD_CLOEXEC) == 0 && fcntl(fd, F_SETFL, flags | O_NONBLOCK) == 0) {
            CWViewerPad *pad = [[CWViewerPad alloc] initWithSocket:fd];
            if (pad) return (__bridge_retained void *)pad;
        }
        close(fd);
        return NULL;
    }
}

void cw_pad_close(void *token)
{
    if (!token) return;
    @autoreleasepool {
        CWViewerPad *pad = (__bridge_transfer CWViewerPad *)token;
        [pad finish];
    }
}
