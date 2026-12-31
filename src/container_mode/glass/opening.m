// Adapted from AetherGlass desktop/macos/Splash.h (J-x-Z, Apache-2.0).
// Only the panel requests an opening. Never activate the app or take focus
// from a desktop, a guest window, or the user's next foreground application.
#import <Cocoa/Cocoa.h>

extern int cw_opening_frame(double seconds, void *pixels, uint32_t edge,
                            uint32_t capacity, double fades[3]);

@interface CWAetherArtwork : NSView
@property(nonatomic) NSUInteger edge;
@property(nonatomic) double caption;
@property(nonatomic) double focus;
@property(nonatomic,strong) NSImage *mark;
@property(nonatomic,strong) NSMutableData *pixels;
@end

@implementation CWAetherArtwork
- (BOOL)isOpaque { return NO; }
- (void)text:(NSString *)s scale:(double)size baseline:(double)y {
    double side = self.bounds.size.height;
    NSFontWeight weight = size > 18 ? NSFontWeightSemibold : NSFontWeightMedium;
    NSFont *font = [NSFont systemFontOfSize:side*size/560 weight:weight];
    NSShadow *shadow = [[NSShadow alloc] init];
    shadow.shadowColor = [NSColor colorWithWhite:0 alpha:.92*self.caption];
    shadow.shadowBlurRadius = 3;
    shadow.shadowOffset = NSMakeSize(0, -1);
    NSDictionary *style = @{NSFontAttributeName:font,
        NSForegroundColorAttributeName:[NSColor colorWithWhite:1 alpha:self.caption],
        NSShadowAttributeName:shadow};
    NSSize bounds = [s sizeWithAttributes:style];
    [s drawAtPoint:NSMakePoint(round((side-bounds.width)*.5), round(side*(1-y)-bounds.height*.5))
          withAttributes:style];
}
- (void)drawRect:(NSRect)rect {
    CGContextRef context = NSGraphicsContext.currentContext.CGContext;
    CGContextClearRect(context,self.bounds);
    CGDataProviderRef provider = CGDataProviderCreateWithData(NULL,self.pixels.bytes,self.pixels.length,NULL);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image = CGImageCreate(self.edge,self.edge,8,32,4*self.edge,space,
        kCGImageAlphaPremultipliedFirst|kCGBitmapByteOrder32Little,provider,NULL,false,kCGRenderingIntentDefault);
    if (image) {
        CGContextSaveGState(context);
        CGContextSetAlpha(context, 1 - .88 * self.focus);
        CGContextDrawImage(context,self.bounds,image);
        CGContextRestoreGState(context);
        CGImageRelease(image);
    }
    CGColorSpaceRelease(space);
    CGDataProviderRelease(provider);
    if (self.focus > 0) {
        // Match launch.aeth's contour, the icon's 1.2x transform and the
        // top-down origin in pixels.aeth. No tile behind the open centre.
        CGFloat side = self.bounds.size.height;
        CGFloat width = side * .22 * 1024 / (414 * 1.2);
        NSRect r = NSMakeRect(.5 * (side-width), .586*side-width*.5, width, width);
        [self.mark drawInRect:r fromRect:NSZeroRect
                    operation:NSCompositingOperationSourceOver fraction:self.focus];
    }
    if (self.caption > 0) {
        [self text:@"Cocoa-Way" scale:24.5 baseline:.676];
        [self text:@"Powered by AetherLang" scale:11.5 baseline:.736];
    }
}
@end


static NSPanel *CWNewPanel(NSWindow *owner) {
    NSScreen *screen = owner.screen ?: NSScreen.mainScreen;
    NSRect work = owner.frame;
    CGFloat side = MIN(560,floor(MIN(work.size.width, work.size.height)*.93));
    NSRect bounds = NSMakeRect(NSMidX(work)-side*.5,NSMidY(work)-side*.5,side,side);
    NSPanel *panel = [[NSPanel alloc] initWithContentRect:bounds
                      styleMask:NSWindowStyleMaskBorderless|NSWindowStyleMaskNonactivatingPanel
                      backing:NSBackingStoreBuffered defer:NO screen:nil];
    panel.opaque = NO;
    panel.backgroundColor = NSColor.clearColor;
    panel.hasShadow = NO;
    panel.ignoresMouseEvents = YES;
    panel.hidesOnDeactivate = NO;
    panel.excludedFromWindowsMenu = YES;
    panel.releasedWhenClosed = NO;
    panel.animationBehavior = NSWindowAnimationBehaviorNone;
    panel.level = owner.level;
    panel.collectionBehavior = NSWindowCollectionBehaviorTransient |
        NSWindowCollectionBehaviorMoveToActiveSpace | NSWindowCollectionBehaviorFullScreenAuxiliary;
    CWAetherArtwork *art = [[CWAetherArtwork alloc] initWithFrame:NSMakeRect(0,0,side,side)];
    art.edge = MIN(1120,MAX(256,round(side*screen.backingScaleFactor)));
    art.pixels = [NSMutableData dataWithLength:art.edge*art.edge*4];
    panel.contentView = art;
    return panel;
}

@interface CWOpening : NSObject
@property(nonatomic, weak) NSWindow *owner;
@property(nonatomic, strong) NSPanel *panel;
@property(nonatomic, strong) NSTimer *timer;
@property(nonatomic) NSTimeInterval began;
@property(nonatomic) BOOL reveal;
- (void)step:(NSTimer *)timer;
- (void)finish;
@end

static CWOpening *opening;

@implementation CWOpening
- (void)finish {
    [self.timer invalidate];
    self.timer = nil;
    [self.panel orderOut:nil];
    if (self.reveal) {
        self.owner.alphaValue = 1;
        self.owner.ignoresMouseEvents = NO;
    }
    opening = nil;
}
- (void)step:(NSTimer *)timer {
    NSWindow *window = self.owner;
    if (!window.isKeyWindow || !window.visible || window.miniaturized ||
        NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) {
        [self finish];
        return;
    }
    CWAetherArtwork *art = (CWAetherArtwork *)self.panel.contentView;
    double fades[3];
    double t = NSProcessInfo.processInfo.systemUptime - self.began;
    if (cw_opening_frame(t, art.pixels.mutableBytes, (uint32_t)art.edge,
                         (uint32_t)art.pixels.length, fades) != 1) {
        [self finish];
        return;
    }
    art.caption = fades[1];
    double focus = MAX(0, MIN(1, MIN((t-.86)/.28, (1.51-t)/.16)));
    art.focus = art.mark ? focus * focus * (3 - 2 * focus) : 0;
    self.panel.alphaValue = fades[0];
    [art setNeedsDisplay:YES];
    if (!self.panel.visible) {
        [self.panel orderWindow:NSWindowAbove relativeTo:window.windowNumber];
    }
    if (self.reveal) {
        window.alphaValue = fades[2];
        window.ignoresMouseEvents = fades[2] < 0.25;
    }
}
@end

void cw_stop_opening(void) {
    [opening finish];
}

void cw_play_opening(NSWindow *owner, bool reveal, NSImage *mark) {
    if (!owner || opening || NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) return;
    opening = [CWOpening new];
    opening.owner = owner;
    opening.panel = CWNewPanel(owner);
    ((CWAetherArtwork *)opening.panel.contentView).mark = mark;
    opening.began = NSProcessInfo.processInfo.systemUptime;
    opening.reveal = reveal;
    if (reveal) {
        owner.ignoresMouseEvents = YES;
        owner.alphaValue = 0;
    }
    opening.timer = [NSTimer timerWithTimeInterval:1./60 target:opening selector:@selector(step:)
                                         userInfo:nil repeats:YES];
    [NSRunLoop.mainRunLoop addTimer:opening.timer forMode:NSRunLoopCommonModes];
}
