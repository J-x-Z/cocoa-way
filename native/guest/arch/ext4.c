/* Private host-side writer for one freshly formatted, unmounted Linux image.
 * Names are single components, never paths to resolve through guest symlinks. */
#include <errno.h>
#include <string.h>
#include <ext2fs/ext2fs.h>

static ext2_filsys fs;
#define TRY(call) do { errcode_t rc_ = (call); if (rc_) return rc_; } while (0)

errcode_t cw_open(const char *image)
{
    TRY(ext2fs_open(image, EXT2_FLAG_RW | EXT2_FLAG_64BITS, 0, 0, unix_io_manager, &fs));
    return ext2fs_read_bitmaps(fs);
}

errcode_t cw_close(void)
{
    return ext2fs_close_free(&fs);
}

static errcode_t regular(ext2_ino_t parent, ext2_ino_t *ino, const char *data, unsigned length)
{
    struct ext2_inode inode = {.i_mode = LINUX_S_IFREG | 0600, .i_links_count = 1};
    ext2_extent_handle_t handle;
    TRY(ext2fs_new_inode(fs, parent, inode.i_mode, NULL, ino));
    TRY(ext2fs_extent_open2(fs, *ino, &inode, &handle));
    ext2fs_extent_free(handle);
    TRY(ext2fs_write_new_inode(fs, *ino, &inode));
    ext2fs_inode_alloc_stats2(fs, *ino, 1, 0);
    if (length) {
        ext2_file_t file;
        unsigned written = 0;
        TRY(ext2fs_file_open(fs, *ino, EXT2_FILE_WRITE, &file));
        errcode_t rc = ext2fs_file_write(file, data, length, &written);
        TRY(ext2fs_file_close(file));
        if (rc || written != length) return rc ? rc : EIO;
    }
    return 0;
}

errcode_t cw_add(ext2_ino_t parent, const char *name, unsigned mode, unsigned uid,
                 unsigned gid, unsigned mtime, const char *data, unsigned length,
                 ext2_ino_t hardlink, ext2_ino_t *out)
{
    ext2_ino_t ino = hardlink;
    if (!parent || !name[0] || strchr(name, '/') || strlen(name) > EXT2_NAME_LEN ||
        !strcmp(name, ".") || !strcmp(name, "..") || uid > 65535 || gid > 65535)
        return EINVAL;
    if (LINUX_S_ISREG(mode) && !hardlink)
        TRY(regular(parent, &ino, data, length));

    for (int i = 0; ; ++i) {
        errcode_t rc;
        if (LINUX_S_ISREG(mode))
            rc = ext2fs_link(fs, parent, name, ino, EXT2_FT_REG_FILE);
        else if (LINUX_S_ISDIR(mode) && !hardlink)
            rc = ext2fs_mkdir(fs, parent, 0, name);
        else if (LINUX_S_ISLNK(mode) && !hardlink)
            rc = ext2fs_symlink(fs, parent, 0, name, data);
        else
            return EINVAL;
        if (!rc) break;
        if (i || rc != EXT2_ET_DIR_NO_SPACE) return rc;
        TRY(ext2fs_expand_dir(fs, parent));
    }
    if (!ino) TRY(ext2fs_lookup(fs, parent, name, (int)strlen(name), NULL, &ino));
    struct ext2_inode inode;
    TRY(ext2fs_read_inode(fs, ino, &inode));
    if ((inode.i_mode & LINUX_S_IFMT) != (mode & LINUX_S_IFMT)) return EINVAL;
    if (hardlink) {
        if (inode.i_links_count >= EXT2_LINK_MAX) return EMLINK;
        ++inode.i_links_count;
    } else {
        inode.i_mode = mode;
        inode.i_uid = uid;
        inode.i_gid = gid;
        inode.i_mtime = inode.i_atime = inode.i_ctime = mtime;
    }
    TRY(ext2fs_write_inode(fs, ino, &inode));
    *out = ino;
    return 0;
}

errcode_t cw_attr(ext2_ino_t ino, const char *name, const char *data, unsigned length)
{
    struct ext2_xattr_handle *h;
    TRY(ext2fs_xattrs_open(fs, ino, &h));
    errcode_t rc = ext2fs_xattrs_read(h);
    if (!rc) rc = ext2fs_xattr_set(h, name, data, length);
    TRY(ext2fs_xattrs_close(&h));
    return rc;
}
