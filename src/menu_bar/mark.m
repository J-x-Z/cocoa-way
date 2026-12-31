// AppKit owns both presentation surfaces. Nothing here drives the VM event loop.
#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>

typedef struct { double amplitude, interference, correlation; } CWLight;
#import "CWMarkData.h"

typedef NS_ENUM(uint32_t, CWMarkMode) {
    CWIdle, CWBoot, CWRunning, CWMultiple, CWPaused
};

typedef struct {
    CGFloat open, echo, frost, progress, pulse;
    CWLight light;
} CWPose;

static CWPose resting(CWMarkMode mode) {
    return (CWPose){ .open = mode == CWIdle ? 0 : mode == CWBoot ? .52 : 1,
                     .echo = mode == CWMultiple, .frost = mode == CWPaused,
                     .progress = 1 };
}

static CWPose transition(CWPose start, CWMarkMode target, CGFloat progress) {
    CWPose end = resting(target);
    if (progress >= 1) return end;
    CGFloat t = MAX(0, progress);
    CGFloat k = t * t * (3 - 2 * t);
    // Sample by elapsed time. A delayed tick skips work instead of queuing frames.
    CWLight q = CWCurve[lround(t * (sizeof(CWCurve) / sizeof(*CWCurve) - 1))];
    return (CWPose){
        .open = start.open + k * (end.open - start.open),
        .echo = start.echo + k * (end.echo - start.echo),
        .frost = start.frost + k * (end.frost - start.frost),
        .progress = t,
        .pulse = 4 * t * (1 - t) * (.35 + .65 * q.amplitude),
        .light = q,
    };
}

// Resolve vector paints once. Do not ask AppKit to reinterpret SVG every time
// the system renders a status item, including on a second display.
static NSImage *raster(CGFloat side, void (^draw)(NSRect)) {
    size_t pixels = side * 2;
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef ctx = CGBitmapContextCreate(NULL, pixels, pixels, 8, 0, space,
                                            (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(space);
    if (!ctx) return nil;
    CGContextScaleCTM(ctx, 2, 2);
    [NSGraphicsContext saveGraphicsState];
    NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithCGContext:ctx flipped:NO];
    draw(NSMakeRect(0, 0, side, side));
    [NSGraphicsContext restoreGraphicsState];
    CGImageRef bitmap = CGBitmapContextCreateImage(ctx);
    CGContextRelease(ctx);
    if (!bitmap) return nil;
    NSImage *image = [[NSImage alloc] initWithCGImage:bitmap size:NSMakeSize(side,side)];
    CGImageRelease(bitmap);
    return image;
}

static NSImage *vectorImage(NSString *svg) {
    NSImage *image = [[NSImage alloc] initWithData:[svg dataUsingEncoding:NSUTF8StringEncoding]];
    if (!image) return nil;
    return raster(svg == CWMenuSVG ? 24 : 128, ^(NSRect rect) {
        [image drawInRect:rect];
    });
}

// Draw only into the current isolated glyph. Never paint a background tile.
static void wave(CGContextRef ctx, CGFloat side, CWPose pose) {
    if (pose.pulse <= 0) return;
    CGFloat w = side * .15;
    CGFloat x = side * (1.36 * pose.progress - .18 + .035 * pose.light.interference);
    CGFloat y = side * (.5 + .045 * pose.light.correlation);
    CGFloat a = pose.pulse * .52;
    CGFloat components[] = { .65,.90,1,0, .89 + .1 * pose.light.correlation,.98,1,a, .65,.90,1,0 };
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGGradientRef gradient = CGGradientCreateWithColorComponents(space, components, NULL, 3);
    CGContextSaveGState(ctx);
    CGContextSetBlendMode(ctx, kCGBlendModeSourceAtop);
    CGContextDrawLinearGradient(ctx, gradient, CGPointMake(x-w,y+w*.42), CGPointMake(x+w,y-w*.42), 0);
    CGContextRestoreGState(ctx);
    CGGradientRelease(gradient);
    CGColorSpaceRelease(space);
}

static NSImage *statusImage(NSImage *glyph, CWPose pose) {
    NSImage *image = raster(18, ^(NSRect rect) {
        CGFloat inset = .4 - .75 * pose.open;
        [glyph drawInRect:NSInsetRect(rect, inset, inset)];
        if (pose.frost > 0) {
            [[NSColor.blackColor colorWithAlphaComponent:pose.frost] setFill];
            for (int i = 0; i < 2; i++) {
                [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(8+i*3,6,1.75,6)
                    xRadius:.55 yRadius:.55] fill];
            }
        } else if (pose.open > 0) {
            [[NSColor.blackColor colorWithAlphaComponent:pose.open] setFill];
            [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(8,7.5,3,3)] fill];
            if (pose.echo > 0) {
                [[NSColor.blackColor colorWithAlphaComponent:pose.echo] setFill];
                [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(12.5,7.5,3,3)] fill];
            }
        }
    });
    image.template = YES;
    image.accessibilityDescription = @"Cocoa-Way";
    return image;
}

// NSStatusItem re-lays out the menu bar when the image changes. Set the
// template once per transition, and let Core Animation interpolate the pulse.
static NSString *const CWReveal = @"com.jxz.cocoa-way.mark";
static void reveal(NSButton *button, NSTimeInterval seconds) {
    button.wantsLayer = YES;
    CALayer *layer = button.layer;
    if (!layer || button.title.length) return;
    NSMutableArray *light = [NSMutableArray array], *offset = [NSMutableArray array];
    for (size_t i = 0; i < sizeof(CWCurve) / sizeof(*CWCurve); i++) {
        CWPose p = transition(resting(CWIdle), CWBoot, (CGFloat)i / 24);
        [light addObject:@(1 - p.pulse * (.27 + .13 * p.light.interference))];
        [offset addObject:@(.86 * p.pulse * p.light.correlation)];
    }
    CAKeyframeAnimation *opacity = [CAKeyframeAnimation animationWithKeyPath:@"opacity"];
    opacity.values = light;
    opacity.duration = seconds;
    CAKeyframeAnimation *fold = [CAKeyframeAnimation animationWithKeyPath:@"transform.translation.y"];
    fold.additive = YES;
    fold.values = offset;
    fold.duration = seconds;
    CAAnimationGroup *group = [CAAnimationGroup animation];
    group.animations = @[opacity, fold];
    group.duration = seconds;
    [layer addAnimation:group forKey:CWReveal];
}

@interface CWFoldView : NSView
@property(nonatomic) CWPose pose;
@end

@implementation CWFoldView {
    NSImage *_inside, *_fold, *_edge;
}

- (instancetype)initWithFrame:(NSRect)frame {
    if ((self = [super initWithFrame:frame])) {
        self.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
        _inside = vectorImage(CWInsideSVG);
        _fold = vectorImage(CWFoldSVG);
        _edge = vectorImage(CWEdgeSVG);
        if (!_inside || !_fold || !_edge) return nil;
    }
    return self;
}

- (void)drawRect:(NSRect)dirty {
    NSRect bounds = self.bounds;
    CGFloat side = NSWidth(bounds);
    CGContextRef ctx = NSGraphicsContext.currentContext.CGContext;
    CGContextClearRect(ctx, NSRectToCGRect(bounds));
    CGContextBeginTransparencyLayer(ctx, NULL);
    CGFloat spread = side * (.012 * _pose.open + _pose.pulse *
                              (.019 + .006 * _pose.light.interference));
    if (_pose.echo > 0) {
        NSRect inset = NSOffsetRect(NSInsetRect(bounds, .094*side, .094*side), .04*side, 0);
        [_inside drawInRect:inset fromRect:NSZeroRect
                  operation:NSCompositingOperationSourceOver fraction:.64 * _pose.echo];
        [_fold drawInRect:inset fromRect:NSZeroRect
                operation:NSCompositingOperationSourceOver fraction:.64 * _pose.echo];
    }
    NSRect face = NSOffsetRect(bounds, -spread, 0);
    // Stretch from the fold, not the image centre: the tips stay joined.
    NSRect inside = face;
    inside.size.width += 6 * spread;
    inside.origin.x -= .62 * 6 * spread;
    [_inside drawInRect:inside];
    [_fold drawInRect:face];
    [_edge drawInRect:face];
    wave(ctx, side, _pose);
    if (_pose.frost > 0) {
        CGContextSetBlendMode(ctx, kCGBlendModeSourceAtop);
        CGContextSetRGBFillColor(ctx, .75, .85, .97, .52 * _pose.frost);
        CGContextFillRect(ctx, NSRectToCGRect(bounds));
    }
    CGContextEndTransparencyLayer(ctx);
}
@end

@interface CWMark : NSObject
@property(nonatomic,weak) NSButton *button;
@property(nonatomic,strong) NSTimer *timer;
- (void)moveTo:(CWMarkMode)mode launch:(BOOL)launch;
- (void)stop;
@end

@implementation CWMark {
    NSImage *_glyph;
    CWFoldView *_view;
    NSView *_previous;
    CWPose _start, _current;
    NSTimeInterval _began, _duration;
    CWMarkMode _mode;
}

- (instancetype)init {
    if ((self = [super init])) {
        _glyph = vectorImage(CWMenuSVG);
        if (!_glyph) return nil;
        [NSWorkspace.sharedWorkspace.notificationCenter addObserver:self
            selector:@selector(accessibilityChanged:)
            name:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification object:nil];
    }
    return self;
}

- (void)releaseDock {
    if (!_view) return;
    NSDockTile *tile = NSApp.dockTile;
    if (tile.contentView == _view) {
        tile.contentView = _previous;
        [tile display];
    }
    _view = nil;
    _previous = nil;
}

- (void)stop {
    [_timer invalidate];
    _timer = nil;
    [self.button.layer removeAnimationForKey:CWReveal];
    [self releaseDock];
    [NSWorkspace.sharedWorkspace.notificationCenter removeObserver:self];
}

- (void)show:(CWPose)pose {
    _current = pose;
    if ((_mode == CWIdle && pose.progress == 1) ||
        NSApp.activationPolicy != NSApplicationActivationPolicyRegular) {
        [self releaseDock];
        return;
    }
    NSDockTile *tile = NSApp.dockTile;
    if (!_view) {
        // setApplicationIconImage: installs a default NSImageView. Borrow
        // that view only; never displace an unrelated custom Dock surface.
        NSView *old = tile.contentView;
        if (old && (![old isKindOfClass:NSImageView.class] ||
                    ((NSImageView *)old).image != NSApp.applicationIconImage)) return;
        _view = [[CWFoldView alloc] initWithFrame:(NSRect){NSZeroPoint, tile.size}];
        if (_view) {
            _previous = old;
            tile.contentView = _view;
        }
    }
    if (_view && tile.contentView == _view) {
        _view.pose = pose;
        [tile display];
    }
}

- (void)finish {
    [_timer invalidate];
    _timer = nil;
    [self show:resting(_mode)];
}

- (BOOL)reduceMotion {
    return NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
}

- (void)accessibilityChanged:(NSNotification *)note {
    if (self.reduceMotion) {
        [self.button.layer removeAnimationForKey:CWReveal];
        if (_timer) [self finish];
    }
}

- (void)tick:(NSTimer *)timer {
    if (timer != _timer) return;
    CGFloat t = (NSProcessInfo.processInfo.systemUptime - _began) / _duration;
    if (t >= 1 || !self.button) [self finish];
    else [self show:transition(_start, _mode, t)];
}

- (void)moveTo:(CWMarkMode)mode launch:(BOOL)launch {
    if (!launch && _mode == mode) return;
    _mode = mode;
    [_timer invalidate];
    _timer = nil;
    [self.button.layer removeAnimationForKey:CWReveal];
    self.button.image = statusImage(_glyph, resting(mode));
    if (self.reduceMotion) {
        [self finish];
        return;
    }
    _start = _current;
    _duration = launch || mode == CWBoot ? .58 : .37;
    reveal(self.button, _duration);
    if (NSApp.activationPolicy != NSApplicationActivationPolicyRegular) {
        [self finish];
        return;
    }
    _began = NSProcessInfo.processInfo.systemUptime;
    [self show:transition(_start, mode, 0)];
    if (!_view) return;
    _timer = [NSTimer timerWithTimeInterval:1.0/24 target:self selector:@selector(tick:)
                                   userInfo:nil repeats:YES];
    _timer.tolerance = .004;
    [NSRunLoop.mainRunLoop addTimer:_timer forMode:NSRunLoopCommonModes];
}
@end

// All three entry points run on the AppKit main thread. The first machine
// snapshot may precede creation of the status item; retain only its target.
static CWMark *mark;
static CWMarkMode pending;

void cw_mark_update(uint32_t mode) {
    pending = mode;
    [mark moveTo:pending launch:NO];
}

void cw_mark_attach(NSButton *button) {
    if (mark && mark.button == button) return;
    [mark stop];
    mark = [[CWMark alloc] init];
    if (!mark) {
        button.image = [NSImage imageWithSystemSymbolName:@"display" accessibilityDescription:@"Cocoa-Way"];
        return;
    }
    mark.button = button;
    [mark moveTo:pending launch:YES];
}

void cw_mark_detach(void) {
    [mark stop];
    mark = nil;
    pending = CWIdle;
}
