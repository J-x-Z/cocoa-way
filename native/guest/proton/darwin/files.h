#import "runtime.h"

NSString *kitDirectory(Session *s);
NSDictionary *preflight(NSString *kit, Session *s, BOOL full, NSMutableDictionary *stamps);
BOOL unchanged(NSString *kit, NSDictionary *stamps);
BOOL privateDirectory(NSString *path, BOOL fresh);
BOOL writeJSON(int fd, NSDictionary *object);
BOOL recordJSON(NSString *file, NSDictionary *object);
NSString *readLog(NSString *file);
NSDictionary *diskIdentity(struct stat info);
BOOL cloneDisk(Session *s, NSString *disk, NSString *source, NSString *dir,
               NSString *receipt, struct stat *clone);
BOOL reclaimDisk(Session *s, NSString *disk, struct stat clone);

NSDictionary *statusManifest(NSString *kit, Session *s);

BOOL borrow(NSString *kit, Session *s, NSDictionary *manifest, NSMutableDictionary *stamps);
BOOL giveBack(NSString *kit, Session *s, NSDictionary *stamps);
