/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_TIMEKEEPING_READ_EXPORTS_H
#define _LINUX_TIMEKEEPING_READ_EXPORTS_H

struct timespec64;

void ktime_get_real_ts64(struct timespec64 *ts);
void ktime_get_raw_ts64(struct timespec64 *ts);
void ktime_get_coarse_real_ts64(struct timespec64 *ts);
void ktime_get_coarse_ts64(struct timespec64 *ts);

#endif /* _LINUX_TIMEKEEPING_READ_EXPORTS_H */
