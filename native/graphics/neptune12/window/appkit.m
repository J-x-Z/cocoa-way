#import <AppKit/AppKit.h>
#include <math.h>
#include <pthread.h>
#include "appkit.h"
#include "../../core/extent.h"

@interface CWNWindowOwner : NSObject <NSWindowDelegate, NSApplicationDelegate> {
@public
    NSWindow *window;
    cwn_window_close request;
    void *argument;
    int status;
    BOOL finished;
}
@end

@implementation CWNWindowOwner
- (void)requestClose
{
    cwn_window_close notify=request;
    if (!notify) return;
    request=NULL;
    [window standardWindowButton:NSWindowCloseButton].enabled=NO;
    notify(argument);
}

- (BOOL)windowShouldClose:(NSWindow *)senderWindow
{
    (void)senderWindow;
    [self requestClose];
    return NO; // Keep the layer mounted through the final display return.
}

- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)application
{
    (void)application;
    [self requestClose];
    return NSTerminateCancel;
}

- (void)finish:(int)result
{
    status=result;
    finished=YES;
    request=NULL;
    window.delegate=nil;
    [window close];
    [NSApp stop:nil];
    [NSApp postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined
        location:NSZeroPoint modifierFlags:0 timestamp:0 windowNumber:0 context:nil
        subtype:0 data1:0 data2:0] atStart:NO];
}
@end

static NSWindow *make_window(NSScreen *screen, uint32_t width, uint32_t height)
{
    NSSize bounds=screen.visibleFrame.size;
    CGFloat fit=MIN(1.0,MIN(bounds.width*0.88/width,bounds.height*0.84/height));
    if (!(fit>0)) return nil;
    NSRect rect=NSMakeRect(0,0,floor(width*fit),floor(height*fit));
    NSWindow *w=[[NSWindow alloc] initWithContentRect:rect
        styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskResizable
        backing:NSBackingStoreBuffered defer:NO screen:screen];
    w.releasedWhenClosed=NO;
    w.title=@"Cocoa-Way";
    w.collectionBehavior=NSWindowCollectionBehaviorFullScreenPrimary;
    w.tabbingMode=NSWindowTabbingModeDisallowed;
    w.contentMinSize=NSMakeSize(320,180);
    w.backgroundColor=NSColor.blackColor;
    w.contentView.wantsLayer=YES;
    [w center];
    return w;
}

int cwn_window_run(uint32_t width, uint32_t height, cwn_window_worker worker,
                   cwn_window_close request, void *user)
{
    if (!pthread_main_np() || NSApp || !worker || !request || !cwn_valid_extent(width,height)) return -1;
    @autoreleasepool {
        NSApplication *app=[NSApplication sharedApplication];
        if (![app setActivationPolicy:NSApplicationActivationPolicyAccessory]) return -1;
        [app finishLaunching];
        CWNWindowOwner *owner=[CWNWindowOwner new];
        if (!owner || !(owner->window=make_window(NSScreen.mainScreen,width,height))) return -1;
        owner->request=request;
        owner->argument=user;
        app.delegate=owner;
        owner->window.delegate=owner;
        cwn_display *output=cwn_display_stage((__bridge void *)owner->window.contentView);
        if (!output) {
            app.delegate=nil;
            owner->window.delegate=nil;
            [owner->window close];
            return -1;
        }
        [NSThread detachNewThreadWithBlock:^{ @autoreleasepool {
            cwn_display *display=output;
            int result=worker(user,&display);
            if (display) {
                cwn_display_stop(&display,NULL);
                result=-1;
            }
            // Enqueued after display_stop's main-thread layer removal.
            dispatch_async(dispatch_get_main_queue(),^{ [owner finish:result]; });
        }}];
        while (!owner->finished) [app run];
        app.delegate=nil;
        return owner->status;
    }
}
