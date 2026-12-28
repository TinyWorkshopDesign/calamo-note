// Loaded into the app by PencilInputTests: XCUITest has no Pencil, and the gesture that iPadOS
// thinks to see cannot be made on request. Touches become those of a Pencil, and a recognizer on
// the window takes each of them away from the view at its sixth movement, as that one does.
#import <UIKit/UIKit.h>
#import <UIKit/UIGestureRecognizerSubclass.h>
#import <objc/runtime.h>
#import <dlfcn.h>

static NSString *mode(void) { return NSProcessInfo.processInfo.environment[@"STAND"]; }

@interface StandGate : UIGestureRecognizer { int moves; }
@end
@implementation StandGate
- (void)touchesMoved:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    if (++moves != 6) return;
    NSString *what = mode();
    if ([what isEqual:@"take"]) {
        self.state = UIGestureRecognizerStateEnded;
    } else if ([what isEqual:@"leave"]) {
        [NSNotificationCenter.defaultCenter postNotificationName:UISceneWillDeactivateNotification object:((UIWindow *)self.view).windowScene];
    } else if ([what isEqual:@"all"]) {
        for (UIGestureRecognizer *g in touches.anyObject.gestureRecognizers)
            if ([NSStringFromClass(g.class) containsString:@"PencilInput"]) { g.enabled = NO; g.enabled = YES; }
    }
}
- (void)touchesEnded:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    if (self.state == UIGestureRecognizerStatePossible) self.state = UIGestureRecognizerStateFailed;
}
- (void)reset { [super reset]; moves = 0; }
@end

@interface UITouch (Stand)
@end
@implementation UITouch (Stand)
/// STAND_TOUCH names a file: with "finger" in it touches are those of a finger for as long as it says so.
- (UITouchType)stand_type {
    NSString *file = NSProcessInfo.processInfo.environment[@"STAND_TOUCH"];
    if (file && [[NSString stringWithContentsOfFile:file encoding:NSUTF8StringEncoding error:nil] isEqual:@"finger"]) return UITouchTypeDirect;
    return UITouchTypePencil;
}
@end

/// STAND_KEYS: as with a keyboard connected, for which iPadOS and iOS keep theirs off the screen. Tests of the interface
/// have that turned off by their tools: here it is on again, and the system decides by itself what stays on the screen.
static BOOL yes(id self, SEL _cmd) { return YES; }

static void attachKeys(void) {
    void (*attach)(BOOL, int) = dlsym(RTLD_DEFAULT, "GSEventSetHardwareKeyboardAttached");
    if (!attach) attach = dlsym(dlopen("/System/Library/PrivateFrameworks/GraphicsServices.framework/GraphicsServices", RTLD_NOW), "GSEventSetHardwareKeyboardAttached");
    if (attach) attach(YES, 0); else NSLog(@"STAND: no keyboard to attach");
}

static void keepKeysOff(void) {
    for (NSString *name in @[@"UIKeyboardImpl", @"_UIKeyboardStateManager", @"TIPreferencesController"]) {
        Method m = class_getInstanceMethod(NSClassFromString(name), NSSelectorFromString(@"automaticMinimizationEnabled"));
        if (m) method_setImplementation(m, (IMP)yes); else NSLog(@"STAND: %@ decides nothing", name);
    }
}

__attribute__((constructor)) static void start(void) {
    if (NSProcessInfo.processInfo.environment[@"STAND_KEYS"]) {
        keepKeysOff();
        for (NSString *name in @[UIApplicationDidFinishLaunchingNotification, UIApplicationDidBecomeActiveNotification, UIWindowDidBecomeKeyNotification])
            [NSNotificationCenter.defaultCenter addObserverForName:name object:nil queue:nil usingBlock:^(NSNotification *note) { attachKeys(); }];
    }
    if (!mode()) return;
    method_exchangeImplementations(class_getInstanceMethod(UITouch.class, @selector(type)), class_getInstanceMethod(UITouch.class, @selector(stand_type)));
    [NSNotificationCenter.defaultCenter addObserverForName:UIWindowDidBecomeKeyNotification object:nil queue:nil usingBlock:^(NSNotification *note) {
        UIWindow *window = note.object;
        for (UIGestureRecognizer *g in window.gestureRecognizers) if ([g isKindOfClass:StandGate.class]) return;
        [window addGestureRecognizer:[StandGate new]];
    }];
}
