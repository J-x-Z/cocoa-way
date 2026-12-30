#import <Foundation/Foundation.h>

#define CW_NS @"metal-vz-graphics-app-fte-ready-a1"
#define CW_VEE @"74c8b777f935ecafb87685bf1de37a95d4cf3cd0fc33a03e8cef3dd8f3ec2447"
#define MIB (1024ULL * 1024ULL)
#define CW_BOOL(condition) ((condition) ? @YES : @NO)

BOOL CWProvider(NSString *log);
NSDictionary *CWEvidence(NSString *host, NSString *serial, NSArray<NSString *> *hashNames);
