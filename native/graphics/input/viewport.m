#import <AppKit/AppKit.h>
#include <dispatch/dispatch.h>

// Windowed preference and transient AppKit state are independent. A green
// button transition must not change the user's preference for the next resize.
@interface CWViewportState : NSObject
@property(nonatomic) BOOL keep;
@property(nonatomic, strong) NSObject *transition;
@end
@implementation CWViewportState
@end

static BOOL fullscreen(NSWindow *window)
{
    return (window.styleMask & NSWindowStyleMaskFullScreen) != 0;
}

static BOOL canToggle(NSWindow *window)
{
    return fullscreen(window) || ((window.styleMask & NSWindowStyleMaskResizable) &&
           !(window.collectionBehavior & NSWindowCollectionBehaviorFullScreenNone));
}

// View::create installs CAMetalLayer on winit's ns_view. It can be a child
// of the content view, and the title suffix varies with pointer capture.
static BOOL hasSurface(NSView *view, Class metal)
{
    if (!view || view.isHidden) return NO;
    if ([view.layer isKindOfClass:metal]) return YES;
    for (NSView *child in view.subviews)
        if (hasSurface(child, metal)) return YES;
    return NO;
}

static BOOL viewerWindow(NSWindow *window)
{
    return window && ![window isKindOfClass:NSPanel.class] && !window.sheetParent &&
           !window.parentWindow && !window.ignoresMouseEvents &&
           !(window.collectionBehavior & NSWindowCollectionBehaviorFullScreenAuxiliary) &&
           [window.title hasPrefix:@"Cocoa-Way | "];
}

static NSWindow *menuWindow(void)
{
    NSWindow *w = NSApp.keyWindow;
    if (!NSApp.isActive || NSApp.modalWindow || !viewerWindow(w) || !w.isKeyWindow ||
        !w.isVisible || !w.isOnActiveSpace || w.isMiniaturized || w.attachedSheet ||
        w.inLiveResize || !hasSurface(w.contentView, NSClassFromString(@"CAMetalLayer")))
        return nil;
    return w;
}

@interface CWViewport : NSObject <NSMenuItemValidation> {
    NSMapTable<NSWindow *, CWViewportState *> *_windows;
    NSMenuItem *_root, *_toggle, *_keep;
    __weak NSWindow *_shown;
    NSObject *_pending;
    BOOL _zh, _validating, _invoking;
}
- (BOOL)fixed:(NSView *)view;
- (void)finish;
@end

// Only the dedicated long-session viewer opens this adapter. The C token
// owns it; resize lookups and deferred menu actions never extend its lifetime.
static __weak CWViewport *activeViewport;

@implementation CWViewport

- (instancetype)init
{
    if (!(self = [super init])) return nil;
    _windows = [NSMapTable weakToStrongObjectsMapTable];
    _zh = [NSLocale.preferredLanguages.firstObject hasPrefix:@"zh"];
    NSMenu *bar = NSApp.mainMenu;
    NSString *title = _zh ? @"显示" : @"View";
    NSMenu *menu = [bar itemWithTitle:title].submenu;
    if (!menu) {
        _root = [[NSMenuItem alloc] initWithTitle:title action:nil keyEquivalent:@""];
        menu = [[NSMenu alloc] initWithTitle:title];
        _root.submenu = menu;
        [bar addItem:_root];
    }
    _toggle = [[NSMenuItem alloc] initWithTitle:_zh ? @"进入全屏" : @"Enter Full Screen"
                                          action:@selector(requestFullScreen:) keyEquivalent:@""];
    _keep = [[NSMenuItem alloc] initWithTitle:_zh ? @"调整窗口时保持游戏分辨率" :
                                                    @"Keep Game Resolution When Resizing"
                                        action:@selector(toggleKeep:) keyEquivalent:@""];
    _keep.toolTip = _zh ? @"下次调整此窗口大小时生效。全屏时始终保持游戏分辨率。" :
        @"Applies on the next resize of this window. Full screen always keeps the game resolution.";
    for (NSMenuItem *item in @[_toggle, _keep]) {
        item.target = self;
        [menu addItem:item];
    }

    NSNotificationCenter *nc = NSNotificationCenter.defaultCenter;
    for (NSString *name in @[NSWindowWillEnterFullScreenNotification, NSWindowWillExitFullScreenNotification])
        [nc addObserver:self selector:@selector(willChange:) name:name object:nil];
    for (NSString *name in @[NSWindowDidEnterFullScreenNotification, NSWindowDidExitFullScreenNotification,
                             NSWindowWillStartLiveResizeNotification])
        [nc addObserver:self selector:@selector(settled:) name:name object:nil];
    [nc addObserver:self selector:@selector(invalidate:) name:NSWindowWillCloseNotification object:nil];
    [nc addObserver:self selector:@selector(invalidate:) name:NSWindowDidResignKeyNotification object:nil];
    [nc addObserver:self selector:@selector(invalidate:) name:NSApplicationWillResignActiveNotification object:NSApp];
    return self;
}

- (CWViewportState *)state:(NSWindow *)window
{
    CWViewportState *state = [_windows objectForKey:window];
    if (!state) {
        state = [CWViewportState new];
        [_windows setObject:state forKey:window];
    }
    return state;
}

- (void)invalidate:(NSNotification *)note
{
    if (note.object == NSApp || note.object == _shown) {
        _shown = nil;
        _pending = nil;
    }
    if ([note.name isEqual:NSWindowWillCloseNotification])
        [_windows removeObjectForKey:note.object];
}

- (void)beginTransition:(NSWindow *)w
{
    CWViewportState *state = [self state:w];
    if (state.transition) return;
    NSObject *ticket = [NSObject new];
    state.transition = ticket;
    // Failures are delegate callbacks, not the matching Did notifications.
    // Don't replace winit's delegate. A missed completion falls back to the
    // actual style mask, never another toggle or a forced Space change.
    __weak CWViewportState *weakState = state;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        CWViewportState *current = weakState;
        if (current.transition == ticket) current.transition = nil;
    });
}

- (void)willChange:(NSNotification *)note
{
    NSWindow *w = note.object;
    if (![_windows objectForKey:w] &&
        (!viewerWindow(w) || !hasSurface(w.contentView, NSClassFromString(@"CAMetalLayer")))) return;
    if (_shown == w) _pending = nil;
    [self beginTransition:w];
}

- (void)settled:(NSNotification *)note
{
    [_windows objectForKey:note.object].transition = nil;
}

- (BOOL)fixed:(NSView *)view
{
    NSWindow *window = view.window;
    if (!window) return NO;
    // AppKit may temporarily resign key or reparent a view during a Space
    // transition. Never use the current key window to answer a resize query.
    CWViewportState *state = [_windows objectForKey:window];
    if (!state) {
        if (!viewerWindow(window) || ![view.layer isKindOfClass:NSClassFromString(@"CAMetalLayer")])
            return NO;
        state = [self state:window];
    }
    return fullscreen(window) || state.transition || state.keep;
}

- (BOOL)validateMenuItem:(NSMenuItem *)item
{
    if (_validating || _invoking || _pending || activeViewport != self) return NO;
    _validating = YES;
    NSWindow *window = menuWindow();
    _shown = window;
    CWViewportState *state = window ? [_windows objectForKey:window] : nil;
    BOOL full = fullscreen(window);
    BOOL enabled = window && !state.transition;
    if (item == _toggle) {
        NSString *title = full ? (_zh ? @"退出全屏" : @"Exit Full Screen") :
                                 (_zh ? @"进入全屏" : @"Enter Full Screen");
        if (![item.title isEqualToString:title]) item.title = title;
        enabled = enabled && canToggle(window);
    } else if (item == _keep) {
        NSControlStateValue mark = full || state.keep ? NSControlStateValueOn : NSControlStateValueOff;
        if (item.state != mark) item.state = mark;
        enabled = enabled && !full;
    } else {
        enabled = NO;
    }
    _validating = NO;
    return enabled;
}

- (NSWindow *)actionWindow
{
    if (_pending || _invoking || _validating || activeViewport != self) return nil;
    NSWindow *window = menuWindow();
    if (!window || window != _shown || [_windows objectForKey:window].transition) return nil;
    return window;
}

- (void)toggleKeep:(NSMenuItem *)sender
{
    NSWindow *window = [self actionWindow];
    if (sender != _keep || !window || fullscreen(window)) return;
    CWViewportState *state = [self state:window];
    state.keep = !state.keep;
    sender.state = state.keep ? NSControlStateValueOn : NSControlStateValueOff;
}

- (void)requestFullScreen:(NSMenuItem *)sender
{
    NSWindow *window = [self actionWindow];
    if (sender != _toggle || !window || !canToggle(window)) return;
    BOOL full = fullscreen(window);
    // Leave menu tracking first. A key change or another fullscreen action
    // invalidates this request rather than retargeting a different window.
    NSObject *ticket = [NSObject new];
    _pending = ticket;
    __weak CWViewport *owner = self;
    __weak NSWindow *target = window;
    [NSRunLoop.mainRunLoop performInModes:@[NSDefaultRunLoopMode] block:^{
        CWViewport *session = owner;
        if (!session || session->_pending != ticket) return;
        session->_pending = nil;
        NSWindow *w = target;
        if (!w || w != [session actionWindow] || full != fullscreen(w) || !canToggle(w)) return;
        session->_invoking = YES;
        [session beginTransition:w];
        [w toggleFullScreen:nil];
        session->_invoking = NO;
    }];
}

- (void)finish
{
    [NSNotificationCenter.defaultCenter removeObserver:self];
    _pending = nil;
    _shown = nil;
    for (NSMenuItem *item in @[_toggle, _keep]) {
        item.target = nil;
        [item.menu removeItem:item];
    }
    if (_root && !_root.submenu.numberOfItems) [_root.menu removeItem:_root];
    [_windows removeAllObjects];
}
@end

void *cw_viewport_open(void)
{
    if (!NSThread.isMainThread || !NSApp.mainMenu.numberOfItems || activeViewport) return NULL;
    @autoreleasepool {
        CWViewport *viewport = [CWViewport new];
        activeViewport = viewport;
        return (__bridge_retained void *)viewport;
    }
}

void cw_viewport_close(void *token)
{
    if (!token) return;
    @autoreleasepool {
        CWViewport *viewport = (__bridge_transfer CWViewport *)token;
        activeViewport = nil;
        [viewport finish];
    }
}

int cw_viewport_fixed(void *ns_view)
{
    if (!ns_view || !NSThread.isMainThread) return 0;
    @autoreleasepool {
        return [activeViewport fixed:(__bridge NSView *)ns_view] ? 1 : 0;
    }
}
