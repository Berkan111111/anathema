// Private variadic methods that are only variadic in one class (rt/aot_abi.c class_varsel): revisiond died in
// -[PQLConnection execute:] and fetch: because their arguments stayed on the arm64 stack. `execute:` is also a plain
// method of other classes, so the rule goes by class and selector. Build the library for x86_64, this file for arm64,
// translate it, and compare with objc_class_variadic_test.expected.
#import <Foundation/Foundation.h>

@interface PQLConnection : NSObject
- (NSString *)execute:(NSString *)f, ...;
- (NSString *)fetch:(NSString *)f, ...;
- (NSString *)fetchObjectOfClass:(Class)c sql:(NSString *)f, ...;
@end
@interface PQLConnectionChild : PQLConnection
@end
@interface PlainRunner : NSObject
- (NSString *)execute:(id)o;
@end
@interface TSSPropertyMap : NSObject
+ (instancetype)propertyMapWithPropertiesAndValues:(int)first, ...;
- (instancetype)initWithPropertiesAndValues:(int)first, ...;
@end
@interface TSSPropertySet : NSObject
- (instancetype)initWithProperties:(int)first, ...;
@end
@interface Private : NSObject
+ (NSString *)stringWithValidatedFormat:(NSString *)f validFormatSpecifiers:(NSString *)v, ...;
+ (NSString *)px_errorWithDomain:(NSString *)d code:(long)c underlyingError:(id)e userInfo:(id)u debugDescription:(NSString *)f, ...;
- (NSString *)setHandlerWithTarget:(id)t selector:(SEL)s forKey:(int)k possibleRequiredEntitlements:(NSString *)e, ...;
- (NSString *)validateClass:(NSString *)c hasInstanceMethod:(NSString *)m withFullSignature:(const char *)g, ...;
- (double)performSelector:(SEL)s withThreadKey:(NSString *)k waitTime:(double)w cancelMask:(unsigned)m count:(unsigned)n objects:(id)o, ...;
@end

// a subclass of this program's own calls the library's method through super
@interface OwnMap : TSSPropertyMap
@end
@implementation OwnMap
- (instancetype)initWithPropertiesAndValues:(int)first, ... { return [super initWithPropertiesAndValues:first, 7, 101, 0.5, 201, @"own", 0]; }
@end

int main(void) {
  @autoreleasepool {
    PQLConnection *c = [PQLConnection new];
    printf("1 %s\n", [c execute:@"pragma none"].UTF8String);
    printf("2 %s\n", [c execute:@"a = %@, b = %d", @"text", 7].UTF8String);
    printf("3 %s\n", [c fetch:@"%@ %lld %u %.2f %@", @"x", 1LL << 40, 9u, 2.5, @"y"].UTF8String);
    printf("4 %s\n", [c fetch:@"%d %d %d %d %d %d %d %d", 1, 2, 3, 4, 5, 6, 7, 8].UTF8String);
    printf("5 %s\n", [c fetchObjectOfClass:[NSString class] sql:@"id = %lld and %@", 42LL, @"z"].UTF8String);
    printf("6 %s\n", [[PQLConnectionChild new] execute:@"child %@", @"ok"].UTF8String);
    printf("8 %s\n", [TSSPropertyMap propertyMapWithPropertiesAndValues:1, 5, 100, 2.25, 200, @"text", 2, -6, 199, 1e9, 0].description.UTF8String);
    printf("9 %s\n", [[TSSPropertyMap alloc] initWithPropertiesAndValues:150, 0.125, 250, @"o", 3, 4, 0].description.UTF8String);
    printf("10 %s\n", [OwnMap propertyMapWithPropertiesAndValues:200, @"sub", 0].description.UTF8String);
    printf("11 %s\n", [[OwnMap alloc] initWithPropertiesAndValues:4, 0].description.UTF8String);
    printf("12 %s\n", [[TSSPropertySet alloc] initWithProperties:3, 1, 4, 1, 5, 9, 2, 6, 5, 3, 0].description.UTF8String);
    Private *q = [Private new];
    printf("13 %s\n", [Private stringWithValidatedFormat:@"%@ of %d, %.1f" validFormatSpecifiers:@"<%@> ", @"3", 9, 1.5].UTF8String);
    printf("14 %s\n", [Private px_errorWithDomain:@"d" code:-3 underlyingError:@"e" userInfo:@"u" debugDescription:@"%@ %d %g", @"x", 8, 0.25].UTF8String);
    printf("15 %s\n", [q setHandlerWithTarget:@"t" selector:@selector(main) forKey:12 possibleRequiredEntitlements:@"a", @"b", @"c", nil].UTF8String);
    printf("16 %s\n", [q validateClass:@"C" hasInstanceMethod:@"m" withFullSignature:"v", "@", "i", NULL].UTF8String);
    printf("17 %g\n", [q performSelector:@selector(main) withThreadKey:@"k" waitTime:0.5 cancelMask:2 count:3 objects:@1, @2, @3]);
    printf("7 %s\n", [[PlainRunner new] execute:@(123456789)].UTF8String);
  }
  return 0;
}
