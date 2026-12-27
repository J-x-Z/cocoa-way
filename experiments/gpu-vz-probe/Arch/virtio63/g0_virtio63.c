// SPDX-License-Identifier: GPL-2.0-only
/* Private lab ID 63 only. No GPU commands, userspace ring polling or IRQ polling. */
#include <linux/completion.h>
#include <linux/interrupt.h>
#include <linux/module.h>
#include <linux/scatterlist.h>
#include <linux/slab.h>
#include <linux/spinlock.h>
#include <linux/virtio.h>
#include <linux/virtio_config.h>

static unsigned int rounds = 16;
static unsigned int payload_len = 224;
module_param(rounds, uint, 0444);
MODULE_PARM_DESC(rounds, "Echo rounds, 1..64");
module_param(payload_len, uint, 0444);
MODULE_PARM_DESC(payload_len, "Payload bytes, 1..2048");

struct g0_header {
    __le32 magic;
    __le16 version, opcode;
    __le32 sequence, payload_length;
    __le64 address;
    __le32 memory_length, reserved;
};

struct g0_test {
    struct virtqueue *queue;
    struct completion completed;
    spinlock_t lock;
    u8 *tx, *rx;
    unsigned int used_length;
    atomic_t callbacks, irq_contexts;
    bool wrong_token;
};

static void g0_receive(struct virtqueue *queue)
{
    struct g0_test *test = queue->vdev->priv;
    unsigned long flags;
    unsigned int length;
    void *token;
    spin_lock_irqsave(&test->lock, flags);
    while ((token = virtqueue_get_buf(queue, &length))) {
        test->wrong_token |= token != test;
        test->used_length = length;
        atomic_inc(&test->callbacks);
        if (in_interrupt())
            atomic_inc(&test->irq_contexts);
        pr_info("G0_LAB63_VQ_CALLBACK count=%d length=%u hardirq=%d softirq=%d\n",
                atomic_read(&test->callbacks), length, !!in_hardirq(), !!in_serving_softirq());
        complete(&test->completed);
    }
    spin_unlock_irqrestore(&test->lock, flags);
}

static void g0_release(struct virtio_device *device)
{
    struct g0_test *test = device->priv;
    virtio_reset_device(device);
    device->config->del_vqs(device);
    kfree(test->rx);
    kfree(test->tx);
    kfree(test);
    device->priv = NULL;
}

static int g0_probe(struct virtio_device *device)
{
    struct g0_test *test;
    unsigned int round, i, bytes = sizeof(struct g0_header) + payload_len;
    int error;
    BUILD_BUG_ON(sizeof(struct g0_header) != 32);
    if (!rounds || rounds > 64 || !payload_len || payload_len > 2048)
        return -EINVAL;
    test = kzalloc(sizeof(*test), GFP_KERNEL);
    if (!test)
        return -ENOMEM;
    test->tx = kmalloc(4096, GFP_KERNEL);
    test->rx = kmalloc(4096, GFP_KERNEL);
    if (!test->tx || !test->rx) {
        kfree(test->rx);
        kfree(test->tx);
        kfree(test);
        return -ENOMEM;
    }
    init_completion(&test->completed);
    spin_lock_init(&test->lock);
    atomic_set(&test->callbacks, 0);
    atomic_set(&test->irq_contexts, 0);
    device->priv = test;
    test->queue = virtio_find_single_vq(device, g0_receive, "g0-echo");
    if (IS_ERR(test->queue)) {
        error = PTR_ERR(test->queue);
        kfree(test->rx);
        kfree(test->tx);
        kfree(test);
        device->priv = NULL;
        return error;
    }
    virtio_device_ready(device);
    pr_info("G0_LAB63_KERNEL_BEGIN device=%s mandatory_bit2=%d optional_bit0=%d feature_table=0,2 rounds=%u bytes=%u\n",
            dev_name(&device->dev), virtio_has_feature(device, 2), virtio_has_feature(device, 0),
            rounds, bytes);
    for (round = 0; round < rounds; ++round) {
        struct g0_header *header = (struct g0_header *)test->tx;
        struct scatterlist outgoing, incoming;
        struct scatterlist *segments[] = { &outgoing, &incoming };
        unsigned long flags;
        memset(test->tx, 0, 4096);
        memset(test->rx, 0, 4096);
        header->magic = cpu_to_le32(0x5a563047);
        header->version = cpu_to_le16(1);
        header->opcode = cpu_to_le16(1);
        header->sequence = cpu_to_le32(round + 1);
        header->payload_length = cpu_to_le32(payload_len);
        for (i = 0; i < payload_len; ++i)
            test->tx[sizeof(*header) + i] = (u8)(i * 13 + round);
        sg_init_one(&outgoing, test->tx, bytes);
        sg_init_one(&incoming, test->rx, 4096);
        reinit_completion(&test->completed);
        spin_lock_irqsave(&test->lock, flags);
        error = virtqueue_add_sgs(test->queue, segments, 1, 1, test, GFP_ATOMIC);
        spin_unlock_irqrestore(&test->lock, flags);
        if (error)
            goto failed;
        virtqueue_kick(test->queue);
        if (!wait_for_completion_timeout(&test->completed, msecs_to_jiffies(2000))) {
            error = -ETIMEDOUT;
            goto failed;
        }
        if (test->wrong_token || test->used_length != bytes || memcmp(test->tx, test->rx, bytes)) {
            error = -EBADMSG;
            goto failed;
        }
    }
    if (atomic_read(&test->callbacks) != rounds || atomic_read(&test->irq_contexts) != rounds) {
        error = -EIO;
        goto failed;
    }
    pr_info("G0_LAB63_KERNEL_ECHO_PASS rounds=%u callbacks=%d irq_context_callbacks=%d bytes=%u exact_echo=true\n",
            rounds, atomic_read(&test->callbacks), atomic_read(&test->irq_contexts), bytes);
    return 0;
failed:
    pr_err("G0_LAB63_KERNEL_ECHO_FAIL round=%u error=%d callbacks=%d\n",
           round, error, atomic_read(&test->callbacks));
    g0_release(device);
    return error;
}

static void g0_remove(struct virtio_device *device)
{
    pr_info("G0_LAB63_KERNEL_REMOVE device=%s\n", dev_name(&device->dev));
    g0_release(device);
}

static const struct virtio_device_id g0_ids[] = {
    { 63, VIRTIO_DEV_ANY_ID },
    { 0 },
};
static const unsigned int g0_features[] = { 0, 2 };
static struct virtio_driver g0_driver = {
    .driver.name = "g0_virtio63",
    .id_table = g0_ids,
    .feature_table = g0_features,
    .feature_table_size = ARRAY_SIZE(g0_features),
    .probe = g0_probe,
    .remove = g0_remove,
};
module_virtio_driver(g0_driver);
MODULE_DEVICE_TABLE(virtio, g0_ids);
MODULE_LICENSE("GPL");
MODULE_DESCRIPTION("Cocoa-Way isolated lab63 virtqueue IRQ echo probe");
