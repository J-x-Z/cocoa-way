#ifndef CW_NEPTUNE_VIRGL_CHILD_H
#define CW_NEPTUNE_VIRGL_CHILD_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <spawn.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The server owner supplies BOTH hooks; no default permission or launcher.
 * The two names can be mapped to existing functions when compiling the
 * object target. choose gets the original fixed-width name, before truncation.
 * Returning true only continues virgl creation; it is not a display grant.
 * spawn owns the actual posix_spawn call and returns its normal error code.
 * The child's separate authorization before renderer/UI setup is unchanged. */
#ifndef CWN_VIRGL_OWNER_CHOOSE
#define CWN_VIRGL_OWNER_CHOOSE cwn_virgl_owner_choose
#endif
#ifndef CWN_VIRGL_OWNER_SPAWN
#define CWN_VIRGL_OWNER_SPAWN cwn_virgl_owner_spawn
#endif
bool CWN_VIRGL_OWNER_CHOOSE(uint32_t context, uint32_t capset, const char *name,
                            size_t capacity, bool neptune);
int CWN_VIRGL_OWNER_SPAWN(pid_t *pid, const char *path, posix_spawn_file_actions_t *actions,
                          const posix_spawnattr_t *attributes, char *const argv[],
                          char *const env[], int context_fd);

/* Server only. In the owner's existing spawn wrapper, immediately after
 * successfully spawning the selected Neptune child, pass the context ID
 * and the actual posix_spawn result. Use the creating dispatch thread.
 * This only requests bounded exit grace. It never issues or verifies a
 * rendering permit, changes spawn status, or permits skipping owner checks.
 * The mark is provisional until virgl returns the same PID. False means
 * no selection; never retry against a later worker. */
bool cwn_virgl_display_spawned(uint32_t context, pid_t pid);

#ifdef __cplusplus
}
#endif
#endif
