/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_UDP_SEND_EXPORTS_H
#define _LINUX_UDP_SEND_EXPORTS_H

#include <linux/types.h>

struct sk_buff;

void udp4_hwcsum(struct sk_buff *skb, __be32 src, __be32 dst);
void udp_set_csum(bool nocheck, struct sk_buff *skb, __be32 saddr, __be32 daddr,
		  int len);

#endif /* _LINUX_UDP_SEND_EXPORTS_H */
