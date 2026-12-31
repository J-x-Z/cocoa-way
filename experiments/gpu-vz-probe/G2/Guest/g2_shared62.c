// SPDX-License-Identifier: GPL-2.0-only
/* Private lab ID62, region1. This is not a virtio_gpu/Venus implementation. */
#include <linux/completion.h>
#include <linux/interrupt.h>
#include <linux/io.h>
#include <linux/module.h>
#include <linux/scatterlist.h>
#include <linux/slab.h>
#include <linux/spinlock.h>
#include <linux/virtio.h>
#include <linux/virtio_config.h>

static unsigned int cycles = 16;
module_param(cycles, uint, 0444);
MODULE_PARM_DESC(cycles, "Bounded map/read/write/unmap cycles, 1..32");
static bool max_seed;
module_param(max_seed, bool, 0444);
MODULE_PARM_DESC(max_seed, "One extra guest UINT32_MAX write and host wrap-to-zero cycle");

struct request {
    __le32 magic, opcode, id, logical;
    __le64 offset;
    __le32 seed, status;
};
struct probe {
    struct virtqueue *queue;
    struct completion done;
    spinlock_t lock;
    struct request *tx, *rx;
    void __iomem *aperture;
    unsigned int used, callbacks;
    bool bad_token;
};
static void receive(struct virtqueue *queue)
{
    struct probe *probe = queue->vdev->priv;
    unsigned long flags;
    unsigned int length;
    void *token;
    spin_lock_irqsave(&probe->lock, flags);
    while ((token = virtqueue_get_buf(queue, &length))) {
        probe->used = length;
        probe->callbacks++;
        probe->bad_token |= token != probe;
        complete(&probe->done);
    }
    spin_unlock_irqrestore(&probe->lock, flags);
}
static int exchange(struct probe *probe, u32 opcode, u32 logical, u64 offset, u32 seed, u32 status)
{
    struct scatterlist tx, rx;
    struct scatterlist *segments[] = { &tx, &rx };
    unsigned long flags;
    int error;
    memset(probe->tx, 0, sizeof(*probe->tx));
    memset(probe->rx, 0, sizeof(*probe->rx));
    probe->tx->magic = cpu_to_le32(0x324d5647);
    probe->tx->opcode = cpu_to_le32(opcode);
    probe->tx->id = cpu_to_le32(1);
    probe->tx->logical = cpu_to_le32(logical);
    probe->tx->offset = cpu_to_le64(offset);
    probe->tx->seed = cpu_to_le32(seed);
    sg_init_one(&tx, probe->tx, sizeof(*probe->tx));
    sg_init_one(&rx, probe->rx, sizeof(*probe->rx));
    reinit_completion(&probe->done);
    wmb();
    spin_lock_irqsave(&probe->lock, flags);
    error = virtqueue_add_sgs(probe->queue, segments, 1, 1, probe, GFP_ATOMIC);
    spin_unlock_irqrestore(&probe->lock, flags);
    if (error)
        return error;
    virtqueue_kick(probe->queue);
    if (!wait_for_completion_timeout(&probe->done, msecs_to_jiffies(3000)))
        return -ETIMEDOUT;
    rmb();
    if (probe->used != sizeof(*probe->rx) || probe->bad_token ||
        memcmp(probe->tx, probe->rx, 28) || le32_to_cpu(probe->rx->status) != status)
        return -EBADMSG;
    return 0;
}
static u8 pattern(u32 index, u32 seed)
{
    return (u8)(((u64)index * 13 + (u64)seed * 29) ^ (index >> 7));
}
static int verify(struct probe *probe, u64 offset, u32 logical, u32 seed)
{
    u32 index;
    rmb();
    for (index = 0; index < 16384; index++) {
        u8 expected = index < logical ? pattern(index, seed) : 0;
        if (readb_relaxed(probe->aperture + offset + index) != expected) {
            pr_err("G2_SHARED_BYTE_FAIL offset=%llu index=%u logical=%u seed=%u\n", offset, index, logical, seed);
            return -EBADMSG;
        }
    }
    return 0;
}
static void release(struct virtio_device *device)
{
    struct probe *probe = device->priv;
    virtio_reset_device(device);
    if (device->config->synchronize_cbs)
        device->config->synchronize_cbs(device);
    device->config->del_vqs(device);
    if (probe->aperture)
        iounmap(probe->aperture);
    kfree(probe->tx); kfree(probe->rx); kfree(probe); device->priv = NULL;
}
static int begin(struct virtio_device *device)
{
    struct virtio_shm_region region;
    struct probe *probe;
    unsigned int cycle, index;
    int error;
    BUILD_BUG_ON(sizeof(struct request) != 32);
    if (!cycles || cycles > 32 || PAGE_SIZE != 4096 || !virtio_get_shm_region(device, &region, 1) || region.len != 65536)
        return -EINVAL;
    probe = kzalloc(sizeof(*probe), GFP_KERNEL);
    if (!probe)
        return -ENOMEM;
    probe->tx = kmalloc(sizeof(*probe->tx), GFP_KERNEL);
    probe->rx = kmalloc(sizeof(*probe->rx), GFP_KERNEL);
    if (!probe->tx || !probe->rx) {
        kfree(probe->tx); kfree(probe->rx); kfree(probe); return -ENOMEM;
    }
    init_completion(&probe->done); spin_lock_init(&probe->lock);
    device->priv = probe;
    probe->queue = virtio_find_single_vq(device, receive, "g2-coherence");
    if (IS_ERR(probe->queue)) {
        error = PTR_ERR(probe->queue);
        kfree(probe->tx); kfree(probe->rx); kfree(probe); device->priv = NULL; return error;
    }
    probe->aperture = ioremap_cache(region.addr, region.len);
    if (!probe->aperture) { error = -ENOMEM; goto failed; }
    virtio_device_ready(device);
    pr_info("G2_SHARED_BEGIN guest_page=%lu host_granule=16384 region_id=1 cycles=%u\n", PAGE_SIZE, cycles);
    error = exchange(probe, 1, 4096, 4096, 7, 1);
    if (error)
        goto failed;
    pr_info("G2_UNALIGNED_REJECT_PASS\n");
    for (cycle = 0; cycle < cycles; cycle++) {
        u32 logical = (cycle % 4 + 1) * 4096;
        u64 offset = (cycle % 4) * 16384;
        u32 seed = cycle * 7919 + 17;
        error = exchange(probe, 1, logical, offset, seed, 0);
        if (error || (error = verify(probe, offset, logical, seed)))
            goto failed;
        for (index = 0; index < logical; index++)
            writeb_relaxed(pattern(index, seed + 100), probe->aperture + offset + index);
        wmb();
        error = exchange(probe, 2, logical, offset, seed + 100, 0);
        if (error || (error = verify(probe, offset, logical, seed + 101)))
            goto failed;
        error = exchange(probe, 3, logical, offset, 0, 0);
        if (error || (error = exchange(probe, 4, logical, offset, 0, 0)))
            goto failed;
    }
    if (probe->callbacks != cycles * 4 + 1) { error = -EIO; goto failed; }
    pr_info("G2_SHARED_COHERENCE_PASS cycles=%u callbacks=%u every_byte=true zero_padding=true direct_shared=true\n",
            cycles, probe->callbacks);
    if (max_seed) {
        u32 seed = ~(u32)0;
        error = exchange(probe, 1, 4096, 0, seed - 1, 0);
        if (error || (error = verify(probe, 0, 4096, seed - 1)))
            goto failed;
        for (index = 0; index < 4096; index++)
            writeb_relaxed(pattern(index, seed), probe->aperture + index);
        wmb();
        error = exchange(probe, 2, 4096, 0, seed, 0);
        if (error || (error = verify(probe, 0, 4096, 0)))
            goto failed;
        error = exchange(probe, 3, 4096, 0, 0, 0);
        if (error || (error = exchange(probe, 4, 4096, 0, 0, 0)))
            goto failed;
        if (probe->callbacks != cycles * 4 + 5) { error = -EIO; goto failed; }
        pr_info("G2_MAX_SEED_PASS seed=%u next_seed=0 logical=4096 callbacks=%u zero_padding=true\n",
                seed, probe->callbacks);
    }
    return 0;
failed:
    pr_err("G2_SHARED_FAIL error=%d callbacks=%u\n", error, probe->callbacks);
    release(device); return error;
}
static void remove_probe(struct virtio_device *device) { release(device); pr_info("G2_SHARED_REMOVE_PASS\n"); }
static const struct virtio_device_id ids[] = { { 62, VIRTIO_DEV_ANY_ID }, { 0 } };
static struct virtio_driver g2_driver = { .driver.name = "g2_shared62", .id_table = ids, .probe = begin, .remove = remove_probe };
module_virtio_driver(g2_driver);
MODULE_DEVICE_TABLE(virtio, ids);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("Cocoa-Way G2 bounded shared region coherence lab, not a GPU driver");
