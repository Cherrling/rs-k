/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_PIPE_WATCH_QUEUE_STATE_RUST_H
#define _LINUX_PIPE_WATCH_QUEUE_STATE_RUST_H

#include <linux/watch_queue.h>

void rust_helper_pipe_make_loss_notice(struct watch_notification *notice);

#endif /* _LINUX_PIPE_WATCH_QUEUE_STATE_RUST_H */
