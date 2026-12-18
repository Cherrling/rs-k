/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SCHED_PELT_HW_RUST_H
#define _LINUX_SCHED_PELT_HW_RUST_H

#include <linux/types.h>

struct rq;
struct sched_avg;

struct sched_avg *rust_helper_sched_pelt_rq_avg_hw(struct rq *rq);

#endif /* _LINUX_SCHED_PELT_HW_RUST_H */
