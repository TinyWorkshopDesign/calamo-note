// Loaded into the app by PencilInputTests: XCUITest has no Pencil, and the gesture that iPadOS
// thinks to see cannot be made on request. Touches become those of a Pencil, and a recognizer on
// the window takes each of them away from the view at its sixth movement, as that one does.
#import <UIKit/UIKit.h>
#import <UIKit/UIGestureRecognizerSubclass.h>
#import <objc/runtime.h>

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
- (UITouchType)stand_type { return UITouchTypePencil; }
@end

__attribute__((constructor)) static void start(void) {
    if (!mode()) return;
    method_exchangeImplementations(class_getInstanceMethod(UITouch.class, @selector(type)), class_getInstanceMethod(UITouch.class, @selector(stand_type)));
    [NSNotificationCenter.defaultCenter addObserverForName:UIWindowDidBecomeKeyNotification object:nil queue:nil usingBlock:^(NSNotification *note) {
        UIWindow *window = note.object;
        for (UIGestureRecognizer *g in window.gestureRecognizers) if ([g isKindOfClass:StandGate.class]) return;
        [window addGestureRecognizer:[StandGate new]];
    }];
}
