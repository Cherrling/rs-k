/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_TIMEKEEPING_WRITE_EXPORTS_H
#define _LINUX_TIMEKEEPING_WRITE_EXPORTS_H

struct timespec64;

int do_settimeofday64(const struct timespec64 *ts);

#endif /* _LINUX_TIMEKEEPING_WRITE_EXPORTS_H */
