// SPDX-License-Identifier: GPL-2.0
#include <linux/tcp.h>
#include <linux/tcp-loss-recovery-state-rust.h>
#include <net/tcp_ecn.h>
#include <net/tcp.h>

#ifndef CONFIG_RUST_TCP_LOSS_RECOVERY_STATE
static u32 tcp_rack_reo_wnd(const struct sock *sk)
{
	const struct tcp_sock *tp = tcp_sk(sk);

	if (!tp->reord_seen) {
		/* If reordering has not been observed, be aggressive during
		 * the recovery or starting the recovery by DUPACK threshold.
		 */
		if (inet_csk(sk)->icsk_ca_state >= TCP_CA_Recovery)
			return 0;

		if (tp->sacked_out >= tp->reordering &&
		    !(READ_ONCE(sock_net(sk)->ipv4.sysctl_tcp_recovery) &
		      TCP_RACK_NO_DUPTHRESH))
			return 0;
	}

	/* To be more reordering resilient, allow min_rtt/4 settling delay.
	 * Use min_rtt instead of the smoothed RTT because reordering is
	 * often a path property and less related to queuing or delayed ACKs.
	 * Upon receiving DSACKs, linearly increase the window up to the
	 * smoothed RTT.
	 */
	return min((tcp_min_rtt(tp) >> 2) * tp->rack.reo_wnd_steps,
		   tp->srtt_us >> 3);
}

s32 tcp_rack_skb_timeout(struct tcp_sock *tp, struct sk_buff *skb, u32 reo_wnd)
{
	return tp->rack.rtt_us + reo_wnd -
	       tcp_stamp_us_delta(tp->tcp_mstamp, tcp_skb_timestamp_us(skb));
}

/* RACK loss detection (IETF RFC8985):
 *
 * Marks a packet lost, if some packet sent later has been (s)acked.
 * The underlying idea is similar to the traditional dupthresh and FACK
 * but they look at different metrics:
 *
 * dupthresh: 3 OOO packets delivered (packet count)
 * FACK: sequence delta to highest sacked sequence (sequence space)
 * RACK: sent time delta to the latest delivered packet (time domain)
 *
 * The advantage of RACK is it applies to both original and retransmitted
 * packet and therefore is robust against tail losses. Another advantage
 * is being more resilient to reordering by simply allowing some
 * "settling delay", instead of tweaking the dupthresh.
 *
 * When tcp_rack_detect_loss() detects some packets are lost and we
 * are not already in the CA_Recovery state, either tcp_rack_reo_timeout()
 * or tcp_time_to_recover()'s "Trick#1: the loss is proven" code path will
 * make us enter the CA_Recovery state.
 */
static void tcp_rack_detect_loss(struct sock *sk, u32 *reo_timeout)
{
	struct tcp_sock *tp = tcp_sk(sk);
	struct sk_buff *skb, *n;
	u32 reo_wnd;

	*reo_timeout = 0;
	reo_wnd = tcp_rack_reo_wnd(sk);
	list_for_each_entry_safe(skb, n, &tp->tsorted_sent_queue,
				 tcp_tsorted_anchor) {
		struct tcp_skb_cb *scb = TCP_SKB_CB(skb);
		s32 remaining;

		/* Skip ones marked lost but not yet retransmitted */
		if ((scb->sacked & TCPCB_LOST) &&
		    !(scb->sacked & TCPCB_SACKED_RETRANS))
			continue;

		if (!tcp_skb_sent_after(tp->rack.mstamp,
					tcp_skb_timestamp_us(skb),
					tp->rack.end_seq, scb->end_seq))
			break;

		/* A packet is lost if it has not been s/acked beyond
		 * the recent RTT plus the reordering window.
		 */
		remaining = tcp_rack_skb_timeout(tp, skb, reo_wnd);
		if (remaining <= 0) {
			tcp_mark_skb_lost(sk, skb);
			list_del_init(&skb->tcp_tsorted_anchor);
		} else {
			/* Record maximum wait time */
			*reo_timeout = max_t(u32, *reo_timeout, remaining);
		}
	}
}

bool tcp_rack_mark_lost(struct sock *sk)
{
	struct tcp_sock *tp = tcp_sk(sk);
	u32 timeout;

	if (!tp->rack.advanced)
		return false;

	/* Reset the advanced flag to avoid unnecessary queue scanning */
	tp->rack.advanced = 0;
	tcp_rack_detect_loss(sk, &timeout);
	if (timeout) {
		timeout = usecs_to_jiffies(timeout + TCP_TIMEOUT_MIN_US);
		inet_csk_reset_xmit_timer(sk, ICSK_TIME_REO_TIMEOUT,
					  timeout, inet_csk(sk)->icsk_rto);
	}
	return !!timeout;
}

/* We have waited long enough to accommodate reordering. Mark the expired
 * packets lost and retransmit them.
 */
void tcp_rack_reo_timeout(struct sock *sk)
{
	struct tcp_sock *tp = tcp_sk(sk);
	u32 timeout, prior_inflight;
	u32 lost = tp->lost;

	prior_inflight = tcp_packets_in_flight(tp);
	tcp_rack_detect_loss(sk, &timeout);
	if (prior_inflight != tcp_packets_in_flight(tp)) {
		if (inet_csk(sk)->icsk_ca_state != TCP_CA_Recovery) {
			tcp_enter_recovery(sk, false);
			if (!inet_csk(sk)->icsk_ca_ops->cong_control)
				tcp_cwnd_reduction(sk, 1, tp->lost - lost, 0);
		}
		tcp_xmit_retransmit_queue(sk);
	}
	if (inet_csk(sk)->icsk_pending != ICSK_TIME_RETRANS)
		tcp_rearm_rto(sk);
}

/* RFC6582 NewReno recovery for non-SACK connection. It simply retransmits
 * the next unacked packet upon receiving
 * a) three or more DUPACKs to start the fast recovery
 * b) an ACK acknowledging new data during the fast recovery.
 */
void tcp_newreno_mark_lost(struct sock *sk, bool snd_una_advanced)
{
	const u8 state = inet_csk(sk)->icsk_ca_state;
	struct tcp_sock *tp = tcp_sk(sk);

	if ((state < TCP_CA_Recovery && tp->sacked_out >= tp->reordering) ||
	    (state == TCP_CA_Recovery && snd_una_advanced)) {
		struct sk_buff *skb = tcp_rtx_queue_head(sk);
		u32 mss;

		if (TCP_SKB_CB(skb)->sacked & TCPCB_LOST)
			return;

		mss = tcp_skb_mss(skb);
		if (tcp_skb_pcount(skb) > 1 && skb->len > mss)
			tcp_fragment(sk, TCP_FRAG_IN_RTX_QUEUE, skb,
				     mss, mss, GFP_ATOMIC);

		tcp_mark_skb_lost(sk, skb);
	}
}
#else

struct tcp_sock *rust_helper_tcp_loss_tp(struct sock *sk)
{
	return tcp_sk(sk);
}

u8 rust_helper_tcp_loss_ca_state(const struct sock *sk)
{
	return inet_csk(sk)->icsk_ca_state;
}

void rust_helper_tcp_loss_set_ca_state(struct sock *sk, u8 state)
{
	tcp_set_ca_state(sk, state);
}

bool rust_helper_tcp_loss_is_reno(const struct tcp_sock *tp)
{
	return tcp_is_reno(tp);
}

u32 rust_helper_tcp_loss_get_reord_seen(const struct tcp_sock *tp)
{
	return tp->reord_seen;
}

u32 rust_helper_tcp_loss_get_sacked_out(const struct tcp_sock *tp)
{
	return tp->sacked_out;
}

void rust_helper_tcp_loss_set_sacked_out(struct tcp_sock *tp, u32 value)
{
	tp->sacked_out = value;
}

u32 rust_helper_tcp_loss_get_reordering(const struct tcp_sock *tp)
{
	return tp->reordering;
}

u8 rust_helper_tcp_loss_get_rack_reo_wnd_steps(const struct tcp_sock *tp)
{
	return tp->rack.reo_wnd_steps;
}

u32 rust_helper_tcp_loss_get_srtt_us(const struct tcp_sock *tp)
{
	return tp->srtt_us;
}

struct sk_buff *
rust_helper_tcp_loss_get_retransmit_hint(const struct tcp_sock *tp)
{
	return tp->retransmit_skb_hint;
}

void rust_helper_tcp_loss_set_retransmit_hint(struct tcp_sock *tp,
					      struct sk_buff *skb)
{
	tp->retransmit_skb_hint = skb;
}

u32 rust_helper_tcp_loss_get_retrans_out(const struct tcp_sock *tp)
{
	return tp->retrans_out;
}

void rust_helper_tcp_loss_set_retrans_out(struct tcp_sock *tp, u32 value)
{
	tp->retrans_out = value;
}

u32 rust_helper_tcp_loss_get_lost_out(const struct tcp_sock *tp)
{
	return tp->lost_out;
}

void rust_helper_tcp_loss_set_lost_out(struct tcp_sock *tp, u32 value)
{
	tp->lost_out = value;
}

u32 rust_helper_tcp_loss_get_lost(const struct tcp_sock *tp)
{
	return tp->lost;
}

void rust_helper_tcp_loss_set_lost(struct tcp_sock *tp, u32 value)
{
	tp->lost = value;
}

void rust_helper_tcp_loss_set_undo_marker(struct tcp_sock *tp, u32 value)
{
	tp->undo_marker = value;
}

void rust_helper_tcp_loss_set_undo_retrans(struct tcp_sock *tp, int value)
{
	tp->undo_retrans = value;
}

void rust_helper_tcp_loss_set_rto_stamp(struct tcp_sock *tp, u32 value)
{
	tp->rto_stamp = value;
}

void rust_helper_tcp_loss_set_total_rto(struct tcp_sock *tp, u16 value)
{
	tp->total_rto = value;
}

void rust_helper_tcp_loss_set_total_rto_recoveries(struct tcp_sock *tp,
						   u16 value)
{
	tp->total_rto_recoveries = value;
}

void rust_helper_tcp_loss_set_total_rto_time(struct tcp_sock *tp, u32 value)
{
	tp->total_rto_time = value;
}

u64 rust_helper_tcp_loss_get_tcp_mstamp(const struct tcp_sock *tp)
{
	return tp->tcp_mstamp;
}

u32 rust_helper_tcp_loss_get_rack_rtt_us(const struct tcp_sock *tp)
{
	return tp->rack.rtt_us;
}

u64 rust_helper_tcp_loss_get_rack_mstamp(const struct tcp_sock *tp)
{
	return tp->rack.mstamp;
}

u32 rust_helper_tcp_loss_get_rack_end_seq(const struct tcp_sock *tp)
{
	return tp->rack.end_seq;
}

u32 rust_helper_tcp_loss_get_snd_una(const struct tcp_sock *tp)
{
	return tp->snd_una;
}

u32 rust_helper_tcp_loss_get_tlp_high_seq(const struct tcp_sock *tp)
{
	return tp->tlp_high_seq;
}

void rust_helper_tcp_loss_set_tlp_high_seq(struct tcp_sock *tp, u32 value)
{
	tp->tlp_high_seq = value;
}

void rust_helper_tcp_loss_set_high_seq(struct tcp_sock *tp, u32 value)
{
	tp->high_seq = value;
}

u32 rust_helper_tcp_loss_get_snd_nxt(const struct tcp_sock *tp)
{
	return tp->snd_nxt;
}

void rust_helper_tcp_loss_set_snd_cwnd_cnt(struct tcp_sock *tp, u32 value)
{
	tp->snd_cwnd_cnt = value;
}

void rust_helper_tcp_loss_set_prior_cwnd(struct tcp_sock *tp, u32 value)
{
	tp->prior_cwnd = value;
}

u32 rust_helper_tcp_loss_get_snd_cwnd(const struct tcp_sock *tp)
{
	return tcp_snd_cwnd(tp);
}

void rust_helper_tcp_loss_set_prr_delivered(struct tcp_sock *tp, u32 value)
{
	tp->prr_delivered = value;
}

void rust_helper_tcp_loss_set_prr_out(struct tcp_sock *tp, u32 value)
{
	tp->prr_out = value;
}

void rust_helper_tcp_loss_set_snd_ssthresh(struct tcp_sock *tp, u32 value)
{
	WRITE_ONCE(tp->snd_ssthresh, value);
}

void rust_helper_tcp_loss_set_retrans_stamp(struct tcp_sock *tp, u32 value)
{
	tp->retrans_stamp = value;
}

void rust_helper_tcp_loss_set_prior_ssthresh(struct tcp_sock *tp, u32 value)
{
	tp->prior_ssthresh = value;
}

bool rust_helper_tcp_loss_rack_advanced(const struct tcp_sock *tp)
{
	return tp->rack.advanced;
}

void rust_helper_tcp_loss_set_rack_advanced(struct tcp_sock *tp, bool advanced)
{
	tp->rack.advanced = advanced;
}

bool rust_helper_tcp_loss_dupthresh_disabled(const struct sock *sk)
{
	return READ_ONCE(sock_net(sk)->ipv4.sysctl_tcp_recovery) &
	       TCP_RACK_NO_DUPTHRESH;
}

u32 rust_helper_tcp_loss_min_rtt(const struct tcp_sock *tp)
{
	return tcp_min_rtt(tp);
}

u64 rust_helper_tcp_loss_skb_timestamp_us(const struct sk_buff *skb)
{
	return tcp_skb_timestamp_us(skb);
}

u32 rust_helper_tcp_loss_skb_seq(const struct sk_buff *skb)
{
	return TCP_SKB_CB(skb)->seq;
}

u32 rust_helper_tcp_loss_skb_end_seq(const struct sk_buff *skb)
{
	return TCP_SKB_CB(skb)->end_seq;
}

unsigned int rust_helper_tcp_loss_skb_pcount(const struct sk_buff *skb)
{
	return tcp_skb_pcount(skb);
}

unsigned int rust_helper_tcp_loss_skb_mss(const struct sk_buff *skb)
{
	return tcp_skb_mss(skb);
}

unsigned int rust_helper_tcp_loss_skb_len(const struct sk_buff *skb)
{
	return skb->len;
}

bool rust_helper_tcp_loss_skb_sacked_acked(const struct sk_buff *skb)
{
	return TCP_SKB_CB(skb)->sacked & TCPCB_SACKED_ACKED;
}

bool rust_helper_tcp_loss_skb_lost(const struct sk_buff *skb)
{
	return TCP_SKB_CB(skb)->sacked & TCPCB_LOST;
}

bool rust_helper_tcp_loss_skb_sacked_retrans(const struct sk_buff *skb)
{
	return TCP_SKB_CB(skb)->sacked & TCPCB_SACKED_RETRANS;
}

bool rust_helper_tcp_loss_skb_ever_retrans(const struct sk_buff *skb)
{
	return TCP_SKB_CB(skb)->sacked & TCPCB_EVER_RETRANS;
}

void rust_helper_tcp_loss_skb_set_lost(struct sk_buff *skb)
{
	TCP_SKB_CB(skb)->sacked |= TCPCB_LOST;
}

void rust_helper_tcp_loss_skb_clear_sacked_retrans(struct sk_buff *skb)
{
	TCP_SKB_CB(skb)->sacked &= ~TCPCB_SACKED_RETRANS;
}

struct sk_buff *rust_helper_tcp_loss_tsorted_first(struct tcp_sock *tp)
{
	return list_first_entry_or_null(&tp->tsorted_sent_queue, struct sk_buff,
					tcp_tsorted_anchor);
}

struct sk_buff *rust_helper_tcp_loss_tsorted_next(struct tcp_sock *tp,
						  struct sk_buff *skb)
{
	if (list_is_last(&skb->tcp_tsorted_anchor, &tp->tsorted_sent_queue))
		return NULL;
	return list_next_entry(skb, tcp_tsorted_anchor);
}

void rust_helper_tcp_loss_tsorted_remove(struct sk_buff *skb)
{
	list_del_init(&skb->tcp_tsorted_anchor);
}

struct sk_buff *rust_helper_tcp_loss_rtx_head(const struct sock *sk)
{
	return tcp_rtx_queue_head(sk);
}

void rust_helper_tcp_loss_add_lostretrans_stat(struct sock *sk,
					       unsigned int packets)
{
	NET_ADD_STATS(sock_net(sk), LINUX_MIB_TCPLOSTRETRANSMIT, packets);
}

bool rust_helper_tcp_loss_tlp_pending(const struct tcp_sock *tp)
{
	return tp->tlp_retrans;
}

u32 rust_helper_tcp_loss_current_ssthresh(const struct sock *sk)
{
	return tcp_current_ssthresh(sk);
}

u32 rust_helper_tcp_loss_ca_ssthresh(struct sock *sk)
{
	return inet_csk(sk)->icsk_ca_ops->ssthresh(sk);
}

u32 rust_helper_tcp_loss_packets_in_flight(const struct tcp_sock *tp)
{
	return tcp_packets_in_flight(tp);
}

bool rust_helper_tcp_loss_in_cwnd_reduction(const struct sock *sk)
{
	return tcp_in_cwnd_reduction(sk);
}

bool rust_helper_tcp_loss_ca_cong_control(const struct sock *sk)
{
	return inet_csk(sk)->icsk_ca_ops->cong_control;
}

void rust_helper_tcp_loss_queue_cwr(struct tcp_sock *tp)
{
	tcp_ecn_queue_cwr(tp);
}

void rust_helper_tcp_loss_cwnd_reduction(struct sock *sk, int newly_acked,
					 int newly_lost, int flag)
{
	tcp_cwnd_reduction(sk, newly_acked, newly_lost, flag);
}

void rust_helper_tcp_loss_reset_reo_timer(struct sock *sk, u32 remaining_us)
{
	u32 timeout = usecs_to_jiffies(remaining_us + TCP_TIMEOUT_MIN_US);

	inet_csk_reset_xmit_timer(sk, ICSK_TIME_REO_TIMEOUT, timeout,
				  inet_csk(sk)->icsk_rto);
}

bool rust_helper_tcp_loss_reo_timer_pending(const struct sock *sk)
{
	return inet_csk(sk)->icsk_pending != ICSK_TIME_RETRANS;
}

void rust_helper_tcp_loss_rearm_rto(struct sock *sk)
{
	tcp_rearm_rto(sk);
}

void rust_helper_tcp_loss_fragment_newreno(struct sock *sk, struct sk_buff *skb,
					   unsigned int mss)
{
	tcp_fragment(sk, TCP_FRAG_IN_RTX_QUEUE, skb, mss, mss, GFP_ATOMIC);
}

void rust_helper_tcp_loss_stat_reno_recovery(struct sock *sk)
{
	NET_INC_STATS(sock_net(sk), LINUX_MIB_TCPRENORECOVERY);
}

void rust_helper_tcp_loss_stat_sack_recovery(struct sock *sk)
{
	NET_INC_STATS(sock_net(sk), LINUX_MIB_TCPSACKRECOVERY);
}

#endif /* CONFIG_RUST_TCP_LOSS_RECOVERY_STATE */
