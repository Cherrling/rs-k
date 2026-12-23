// SPDX-License-Identifier: GPL-2.0-or-later
#include <linux/skbuff.h>
#include <linux/sctp.h>
#include <net/gso.h>
#include <net/gro.h>
#include <linux/gso-segment-state-rust.h>

/**
 *	skb_eth_gso_segment - segmentation handler for ethernet protocols.
 *	@skb: buffer to segment
 *	@features: features for the output path (see dev->features)
 *	@type: Ethernet Protocol ID
 */
#ifndef CONFIG_RUST_GSO_SEGMENT_STATE
struct sk_buff *skb_eth_gso_segment(struct sk_buff *skb,
				    netdev_features_t features, __be16 type)
{
	struct sk_buff *segs = ERR_PTR(-EPROTONOSUPPORT);
	struct packet_offload *ptype;

	rcu_read_lock();
	list_for_each_entry_rcu(ptype, &net_hotdata.offload_base, list) {
		if (ptype->type == type && ptype->callbacks.gso_segment) {
			segs = ptype->callbacks.gso_segment(skb, features);
			break;
		}
	}
	rcu_read_unlock();

	return segs;
}
#endif /* !CONFIG_RUST_GSO_SEGMENT_STATE */
EXPORT_SYMBOL(skb_eth_gso_segment);

/**
 *	skb_mac_gso_segment - mac layer segmentation handler.
 *	@skb: buffer to segment
 *	@features: features for the output path (see dev->features)
 */
#ifndef CONFIG_RUST_GSO_SEGMENT_STATE
struct sk_buff *skb_mac_gso_segment(struct sk_buff *skb,
				    netdev_features_t features)
{
	struct sk_buff *segs = ERR_PTR(-EPROTONOSUPPORT);
	struct packet_offload *ptype;
	int vlan_depth = skb->mac_len;
	__be16 type = skb_network_protocol(skb, &vlan_depth);

	if (unlikely(!type))
		return ERR_PTR(-EINVAL);

	__skb_pull(skb, vlan_depth);

	rcu_read_lock();
	list_for_each_entry_rcu(ptype, &net_hotdata.offload_base, list) {
		if (ptype->type == type && ptype->callbacks.gso_segment) {
			segs = ptype->callbacks.gso_segment(skb, features);
			break;
		}
	}
	rcu_read_unlock();

	__skb_push(skb, skb->data - skb_mac_header(skb));

	return segs;
}
#endif /* !CONFIG_RUST_GSO_SEGMENT_STATE */
EXPORT_SYMBOL(skb_mac_gso_segment);
/* openvswitch calls this on rx path, so we need a different check.
 */
#ifndef CONFIG_RUST_GSO_SEGMENT_STATE
static bool skb_needs_check(const struct sk_buff *skb, bool tx_path)
{
	if (tx_path)
		return skb->ip_summed != CHECKSUM_PARTIAL &&
		       skb->ip_summed != CHECKSUM_UNNECESSARY;

	return skb->ip_summed == CHECKSUM_NONE;
}
#endif /* !CONFIG_RUST_GSO_SEGMENT_STATE */

/**
 *	__skb_gso_segment - Perform segmentation on skb.
 *	@skb: buffer to segment
 *	@features: features for the output path (see dev->features)
 *	@tx_path: whether it is called in TX path
 *
 *	This function segments the given skb and returns a list of segments.
 *
 *	It may return NULL if the skb requires no segmentation.  This is
 *	only possible when GSO is used for verifying header integrity.
 *
 *	Segmentation preserves SKB_GSO_CB_OFFSET bytes of previous skb cb.
 */
#ifndef CONFIG_RUST_GSO_SEGMENT_STATE
struct sk_buff *__skb_gso_segment(struct sk_buff *skb,
				  netdev_features_t features, bool tx_path)
{
	struct sk_buff *segs;

	if (unlikely(skb_needs_check(skb, tx_path))) {
		int err;

		/* We're going to init ->check field in TCP or UDP header */
		err = skb_cow_head(skb, 0);
		if (err < 0)
			return ERR_PTR(err);
	}

	/* Only report GSO partial support if it will enable us to
	 * support segmentation on this frame without needing additional
	 * work.
	 */
	if (features & NETIF_F_GSO_PARTIAL) {
		netdev_features_t partial_features = NETIF_F_GSO_ROBUST;
		struct net_device *dev = skb->dev;

		partial_features |= dev->features & dev->gso_partial_features;
		if (!skb_gso_ok(skb, features | partial_features))
			features &= ~NETIF_F_GSO_PARTIAL;
	}

	BUILD_BUG_ON(SKB_GSO_CB_OFFSET +
		     sizeof(*SKB_GSO_CB(skb)) > sizeof(skb->cb));

	SKB_GSO_CB(skb)->mac_offset = skb_headroom(skb);
	SKB_GSO_CB(skb)->encap_level = 0;
	SKB_GSO_CB(skb)->recursion_counter = 0;

	skb_reset_mac_header(skb);
	skb_reset_mac_len(skb);

	segs = skb_mac_gso_segment(skb, features);

	if (segs != skb && unlikely(skb_needs_check(skb, tx_path) && !IS_ERR(segs)))
		skb_warn_bad_offload(skb);

	return segs;
}
#endif /* !CONFIG_RUST_GSO_SEGMENT_STATE */
EXPORT_SYMBOL(__skb_gso_segment);

/**
 * skb_gso_transport_seglen - Return length of individual segments of a gso packet
 *
 * @skb: GSO skb
 *
 * skb_gso_transport_seglen is used to determine the real size of the
 * individual segments, including Layer4 headers (TCP/UDP).
 *
 * The MAC/L2 or network (IP, IPv6) headers are not accounted for.
 */
#ifndef CONFIG_RUST_GSO_SEGMENT_STATE
static unsigned int skb_gso_transport_seglen(const struct sk_buff *skb)
{
	const struct skb_shared_info *shinfo = skb_shinfo(skb);
	unsigned int thlen = 0;

	if (skb->encapsulation) {
		thlen = skb_inner_transport_header(skb) -
			skb_transport_header(skb);

		if (likely(shinfo->gso_type & (SKB_GSO_TCPV4 | SKB_GSO_TCPV6)))
			thlen += inner_tcp_hdrlen(skb);
	} else if (likely(shinfo->gso_type & (SKB_GSO_TCPV4 | SKB_GSO_TCPV6))) {
		thlen = tcp_hdrlen(skb);
	} else if (unlikely(skb_is_gso_sctp(skb))) {
		thlen = sizeof(struct sctphdr);
	} else if (shinfo->gso_type & SKB_GSO_UDP_L4) {
		thlen = sizeof(struct udphdr);
	}
	/* UFO sets gso_size to the size of the fragmentation
	 * payload, i.e. the size of the L4 (UDP) header is already
	 * accounted for.
	 */
	return thlen + shinfo->gso_size;
}

/**
 * skb_gso_network_seglen - Return length of individual segments of a gso packet
 *
 * @skb: GSO skb
 *
 * skb_gso_network_seglen is used to determine the real size of the
 * individual segments, including Layer3 (IP, IPv6) and L4 headers (TCP/UDP).
 *
 * The MAC/L2 header is not accounted for.
 */
static unsigned int skb_gso_network_seglen(const struct sk_buff *skb)
{
	unsigned int hdr_len = skb_transport_header(skb) -
			       skb_network_header(skb);

	return hdr_len + skb_gso_transport_seglen(skb);
}
#endif /* !CONFIG_RUST_GSO_SEGMENT_STATE */

#ifndef CONFIG_RUST_GSO_SEGMENT_STATE
/**
 * skb_gso_mac_seglen - Return length of individual segments of a gso packet
 *
 * @skb: GSO skb
 *
 * skb_gso_mac_seglen is used to determine the real size of the
 * individual segments, including MAC/L2, Layer3 (IP, IPv6) and L4
 * headers (TCP/UDP).
 */
static unsigned int skb_gso_mac_seglen(const struct sk_buff *skb)
{
	unsigned int hdr_len = skb_transport_header(skb) - skb_mac_header(skb);

	return hdr_len + skb_gso_transport_seglen(skb);
}

/**
 * skb_gso_size_check - check the skb size, considering GSO_BY_FRAGS
 *
 * There are a couple of instances where we have a GSO skb, and we
 * want to determine what size it would be after it is segmented.
 *
 * We might want to check:
 * -    L3+L4+payload size (e.g. IP forwarding)
 * - L2+L3+L4+payload size (e.g. sanity check before passing to driver)
 *
 * This is a helper to do that correctly considering GSO_BY_FRAGS.
 *
 * @skb: GSO skb
 *
 * @seg_len: The segmented length (from skb_gso_*_seglen). In the
 *           GSO_BY_FRAGS case this will be [header sizes + GSO_BY_FRAGS].
 *
 * @max_len: The maximum permissible length.
 *
 * Returns true if the segmented length <= max length.
 */
static inline bool skb_gso_size_check(const struct sk_buff *skb,
				      unsigned int seg_len,
				      unsigned int max_len) {
	const struct skb_shared_info *shinfo = skb_shinfo(skb);
	const struct sk_buff *iter;

	if (shinfo->gso_size != GSO_BY_FRAGS)
		return seg_len <= max_len;

	/* Undo this so we can re-use header sizes */
	seg_len -= GSO_BY_FRAGS;

	skb_walk_frags(skb, iter) {
		if (seg_len + skb_headlen(iter) > max_len)
			return false;
	}

	return true;
}
#endif /* !CONFIG_RUST_GSO_SEGMENT_STATE */

/**
 * skb_gso_validate_network_len - Will a split GSO skb fit into a given MTU?
 *
 * @skb: GSO skb
 * @mtu: MTU to validate against
 *
 * skb_gso_validate_network_len validates if a given skb will fit a
 * wanted MTU once split. It considers L3 headers, L4 headers, and the
 * payload.
 */
#ifndef CONFIG_RUST_GSO_SEGMENT_STATE
bool skb_gso_validate_network_len(const struct sk_buff *skb, unsigned int mtu)
{
	return skb_gso_size_check(skb, skb_gso_network_seglen(skb), mtu);
}
#endif /* !CONFIG_RUST_GSO_SEGMENT_STATE */
EXPORT_SYMBOL_GPL(skb_gso_validate_network_len);

/**
 * skb_gso_validate_mac_len - Will a split GSO skb fit in a given length?
 *
 * @skb: GSO skb
 * @len: length to validate against
 *
 * skb_gso_validate_mac_len validates if a given skb will fit a wanted
 * length once split, including L2, L3 and L4 headers and the payload.
 */
#ifndef CONFIG_RUST_GSO_SEGMENT_STATE
bool skb_gso_validate_mac_len(const struct sk_buff *skb, unsigned int len)
{
	return skb_gso_size_check(skb, skb_gso_mac_seglen(skb), len);
}
#endif /* !CONFIG_RUST_GSO_SEGMENT_STATE */
EXPORT_SYMBOL_GPL(skb_gso_validate_mac_len);

#ifdef CONFIG_RUST_GSO_SEGMENT_STATE

void rust_helper_gso_rcu_read_lock(void)
{
	rcu_read_lock();
}

void rust_helper_gso_rcu_read_unlock(void)
{
	rcu_read_unlock();
}

struct packet_offload *rust_helper_gso_offload_first(void)
{
	struct packet_offload *ptype;

	list_for_each_entry_rcu(ptype, &net_hotdata.offload_base, list)
		return ptype;
	return NULL;
}

struct packet_offload *
rust_helper_gso_offload_next(const struct packet_offload *ptype)
{
	struct list_head *next = ptype->list.next;

	if (next == &net_hotdata.offload_base)
		return NULL;
	return list_entry_rcu(next, struct packet_offload, list);
}

__be16 rust_helper_gso_offload_type(const struct packet_offload *ptype)
{
	return ptype->type;
}

bool rust_helper_gso_offload_has_gso(const struct packet_offload *ptype)
{
	return ptype->callbacks.gso_segment;
}

struct sk_buff *rust_helper_gso_offload_call(struct packet_offload *ptype,
					     struct sk_buff *skb,
					     netdev_features_t features)
{
	return ptype->callbacks.gso_segment(skb, features);
}

__be16 rust_helper_gso_network_protocol(struct sk_buff *skb, int *depth)
{
	return skb_network_protocol(skb, depth);
}

void rust_helper_gso_skb_pull(struct sk_buff *skb, unsigned int len)
{
	__skb_pull(skb, len);
}

void rust_helper_gso_skb_restore_mac(struct sk_buff *skb)
{
	__skb_push(skb, skb->data - skb_mac_header(skb));
}

void rust_helper_gso_skb_push(struct sk_buff *skb, unsigned int len)
{
	skb_push(skb, len);
}

unsigned int rust_helper_gso_skb_headlen(const struct sk_buff *skb)
{
	return skb_headlen(skb);
}

unsigned int rust_helper_gso_skb_headroom(const struct sk_buff *skb)
{
	return skb_headroom(skb);
}

int rust_helper_gso_skb_cow_head(struct sk_buff *skb, unsigned int headroom)
{
	return skb_cow_head(skb, headroom);
}

void rust_helper_gso_reset_mac_header(struct sk_buff *skb)
{
	skb_reset_mac_header(skb);
}

void rust_helper_gso_reset_mac_len(struct sk_buff *skb)
{
	skb_reset_mac_len(skb);
}

void rust_helper_gso_warn_bad_offload(const struct sk_buff *skb)
{
	skb_warn_bad_offload(skb);
}

unsigned int rust_helper_gso_transport_header_offset(const struct sk_buff *skb)
{
	return skb_transport_header(skb) - skb->head;
}

unsigned int rust_helper_gso_network_header_offset(const struct sk_buff *skb)
{
	return skb_network_header(skb) - skb->head;
}

unsigned int rust_helper_gso_mac_header_offset(const struct sk_buff *skb)
{
	return skb_mac_header(skb) - skb->head;
}

unsigned int
rust_helper_gso_inner_transport_header_offset(const struct sk_buff *skb)
{
	return skb_inner_transport_header(skb) - skb->head;
}

unsigned int rust_helper_gso_tcp_header_len(const struct sk_buff *skb)
{
	return tcp_hdrlen(skb);
}

unsigned int rust_helper_gso_inner_tcp_header_len(const struct sk_buff *skb)
{
	return inner_tcp_hdrlen(skb);
}

bool rust_helper_gso_skb_is_sctp(const struct sk_buff *skb)
{
	return skb_is_gso_sctp(skb);
}

netdev_features_t rust_helper_gso_dev_features(const struct net_device *dev)
{
	return dev->features;
}

netdev_features_t
rust_helper_gso_dev_partial_features(const struct net_device *dev)
{
	return dev->gso_partial_features;
}

bool rust_helper_gso_skb_gso_ok(struct sk_buff *skb, netdev_features_t features)
{
	return skb_gso_ok(skb, features);
}

bool rust_helper_gso_net_gso_ok(netdev_features_t features, int gso_type)
{
	return net_gso_ok(features, gso_type);
}

void rust_helper_gso_cb_reset(struct sk_buff *skb)
{
	BUILD_BUG_ON(SKB_GSO_CB_OFFSET + sizeof(*SKB_GSO_CB(skb)) >
		     sizeof(skb->cb));

	SKB_GSO_CB(skb)->mac_offset = skb_headroom(skb);
	SKB_GSO_CB(skb)->encap_level = 0;
	SKB_GSO_CB(skb)->recursion_counter = 0;
}

void rust_helper_gso_cb_set_data_offset(struct sk_buff *skb, int offset)
{
	SKB_GSO_CB(skb)->data_offset = offset;
}

void rust_helper_gso_cb_set_csum(struct sk_buff *skb, __wsum csum,
				 unsigned int start)
{
	SKB_GSO_CB(skb)->csum = csum;
	SKB_GSO_CB(skb)->csum_start = start;
}

struct sk_buff *rust_helper_gso_error(int error)
{
	return ERR_PTR(error);
}

bool rust_helper_gso_is_error(const void *pointer)
{
	return IS_ERR(pointer);
}

#endif /* CONFIG_RUST_GSO_SEGMENT_STATE */
