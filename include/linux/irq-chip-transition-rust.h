/* SPDX-License-Identifier: GPL-2.0-only */
#ifndef _LINUX_IRQ_CHIP_TRANSITION_RUST_H
#define _LINUX_IRQ_CHIP_TRANSITION_RUST_H

#include <linux/types.h>

struct cpumask;
struct irq_desc;

void mask_ack_irq(struct irq_desc *desc);

#ifdef CONFIG_RUST_IRQ_CHIP_TRANSITION_STATE

void mask_irq(struct irq_desc *desc);
int irq_activate(struct irq_desc *desc);
int irq_activate_and_startup(struct irq_desc *desc, bool resend);
int irq_startup(struct irq_desc *desc, bool resend, bool force);
void irq_startup_managed(struct irq_desc *desc);
void irq_disable(struct irq_desc *desc);
void irq_shutdown(struct irq_desc *desc);
void irq_shutdown_and_deactivate(struct irq_desc *desc);
void irq_percpu_enable(struct irq_desc *desc, unsigned int cpu);
void irq_percpu_disable(struct irq_desc *desc, unsigned int cpu);
void unmask_irq(struct irq_desc *desc);
void unmask_threaded_irq(struct irq_desc *desc);

#define RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_STARTUP 0U
#define RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_SHUTDOWN 1U
#define RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_ENABLE 2U
#define RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_DISABLE 3U
#define RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK 4U
#define RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_UNMASK 5U
#define RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_MASK_ACK 6U
#define RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_ACK 7U
#define RUST_IRQ_CHIP_TRANSITION_STATE_CALLBACK_EOI 8U

#define RUST_IRQ_CHIP_TRANSITION_STATE_WARN_MANAGED_FORCE 0U
#define RUST_IRQ_CHIP_TRANSITION_STATE_WARN_MANAGED_ACTIVATE 1U
#define RUST_IRQ_CHIP_TRANSITION_STATE_WARN_UNACTIVATED 2U
#define RUST_IRQ_CHIP_TRANSITION_STATE_WARN_ACTIVATE_FAILED 3U

unsigned int rust_helper_irq_chip_tr_state(struct irq_desc *desc);
void rust_helper_irq_chip_tr_set_state(struct irq_desc *desc,
				       unsigned int mask);
void rust_helper_irq_chip_tr_clear_state(struct irq_desc *desc,
					 unsigned int mask);
int rust_helper_irq_chip_tr_depth(struct irq_desc *desc);
void rust_helper_irq_chip_tr_set_depth(struct irq_desc *desc, int depth);
unsigned long rust_helper_irq_chip_tr_chip_flags(struct irq_desc *desc);
bool rust_helper_irq_chip_tr_callback_present(struct irq_desc *desc,
					      unsigned int callback);
int rust_helper_irq_chip_tr_call_callback(struct irq_desc *desc,
					  unsigned int callback);
const struct cpumask *
rust_helper_irq_chip_tr_affinity_mask(struct irq_desc *desc);
bool rust_helper_irq_chip_tr_intersects_online(const struct cpumask *mask);
void rust_helper_irq_chip_tr_percpu_set(struct irq_desc *desc,
					unsigned int cpu);
void rust_helper_irq_chip_tr_percpu_clear(struct irq_desc *desc,
					  unsigned int cpu);
bool rust_helper_irq_chip_tr_percpu_test(struct irq_desc *desc,
					 unsigned int cpu);
bool rust_helper_irq_chip_tr_disable_unlazy(struct irq_desc *desc);
int rust_helper_irq_chip_tr_domain_activate(struct irq_desc *desc);
void rust_helper_irq_chip_tr_domain_deactivate(struct irq_desc *desc);
int rust_helper_irq_chip_tr_setup_affinity(struct irq_desc *desc);
int rust_helper_irq_chip_tr_set_affinity(struct irq_desc *desc);
int rust_helper_irq_chip_tr_check_resend(struct irq_desc *desc);
void rust_helper_irq_chip_tr_clear_resend(struct irq_desc *desc);
void rust_helper_irq_chip_tr_warn(unsigned int kind);

#endif /* CONFIG_RUST_IRQ_CHIP_TRANSITION_STATE */

#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_ENTRY 0U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_DEPTH_ZERO 1U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_STARTED 2U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_MANAGED_NORMAL 3U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_MANAGED_ABORT 4U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_PRE_AFFINITY 5U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_CALLBACK 6U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_ENABLE 7U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_PUBLISH_DISABLED 8U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_PUBLISH_MASKED 9U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_PUBLISH_STARTED 10U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_POST_AFFINITY 11U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_RESEND 12U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_STARTUP_COMPLETE 13U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MANAGED_ENTRY 14U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MANAGED_CLEAR_SHUTDOWN 15U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MANAGED_DEPTH 16U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MANAGED_RESTART 17U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MANAGED_COMPLETE 18U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_ENTRY 19U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_MANAGED 20U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_DOMAIN 21U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_FAILED 22U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_COMPLETE 23U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_STARTUP_ENTRY 24U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_STARTUP_FAILED 25U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ACTIVATE_STARTUP_COMPLETE 26U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_ENTRY 27U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_RESEND_CLEARED 28U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_DEPTH 29U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_CALLBACK 30U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_DISABLE 31U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_PUBLISH_DISABLED 32U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_PUBLISH_MASKED 33U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_CLEAR_STARTED 34U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_SHUTDOWN_COMPLETE 35U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DEACTIVATE_ENTRY 36U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DEACTIVATE_DOMAIN 37U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DEACTIVATE_COMPLETE 38U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_ENTRY 39U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_ALREADY 40U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_CALLBACK 41U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_MASK 42U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_PUBLISH_DISABLED 43U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_PUBLISH_MASKED 44U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_ROLLBACK 45U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_DISABLE_COMPLETE 46U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ENTRY 47U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_SKIP 48U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_CALLBACK 49U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_PUBLISH 50U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ROLLBACK 51U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_COMPLETE 52U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ACK_ENTRY 53U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ACK_CALLBACK 54U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ACK_FALLBACK 55U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ACK_ACK 56U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ACK_ROLLBACK 57U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_MASK_ACK_COMPLETE 58U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_UNMASK_ENTRY 59U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_UNMASK_SKIP 60U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_UNMASK_CALLBACK 61U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_UNMASK_CLEAR 62U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_UNMASK_ROLLBACK 63U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_UNMASK_COMPLETE 64U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_THREADED_ENTRY 65U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_THREADED_EOI 66U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_THREADED_UNMASK 67U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_THREADED_COMPLETE 68U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_ENABLE_ENTRY 69U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_ENABLE_CALLBACK 70U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_ENABLE_FALLBACK 71U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_ENABLE_MASK 72U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_ENABLE_ROLLBACK 73U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_ENABLE_COMPLETE 74U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_DISABLE_ENTRY 75U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_DISABLE_CALLBACK 76U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_DISABLE_FALLBACK 77U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_DISABLE_MASK 78U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_DISABLE_ROLLBACK 79U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PERCPU_DISABLE_COMPLETE 80U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ENABLE_ENTRY 81U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ENABLE_UNMASK 82U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ENABLE_CALLBACK 83U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ENABLE_CLEAR_MASKED 84U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_ENABLE_COMPLETE 85U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PRIVATE_STARTUP_ENTRY 86U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PRIVATE_STARTUP_WARN 87U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PRIVATE_STARTUP_CALLBACK 88U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PRIVATE_STARTUP_PUBLISH 89U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PRIVATE_STARTUP_ROLLBACK 90U
#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_PRIVATE_STARTUP_COMPLETE 91U

#define RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_COUNT 92U

#if defined(CONFIG_RUST_IRQ_CHIP_TRANSITION_STATE) && \
	defined(CONFIG_IRQ_CHIP_TRANSITION_STATE_KUNIT_TEST)

#define RUST_IRQ_CHIP_TRANSITION_STATE_NO_FAILURE UINT_MAX

#define RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_MASK_AFTER_PUBLISH 0U
#define RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_MASK_ACK_AFTER_PUBLISH 1U
#define RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_UNMASK_AFTER_CLEAR 2U
#define RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_STARTUP_AFTER_PUBLISH 3U
#define RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_DISABLE_AFTER_PUBLISH 4U
#define RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_PERCPU_ENABLE_AFTER_PUBLISH 5U
#define RUST_IRQ_CHIP_TRANSITION_STATE_FAIL_PERCPU_DISABLE_AFTER_PUBLISH 6U

#define RUST_IRQ_CHIP_CALLBACK_COUNT 9U
#define RUST_IRQ_CHIP_TRANSITION_STATE_WARN_COUNT 4U
#define RUST_IRQ_CHIP_TRANSITION_STATE_EVENT_COUNT 32U

struct irq_chip_ctx {
	unsigned int state;
	int depth;
	unsigned long chip_flags;
	unsigned int callback_mask;
	int callback_result;
	int domain_result;
	int affinity_result;
	bool affinity_online;
	bool disable_unlazy;
	unsigned int setup_affinity_calls;
	unsigned int managed_affinity_calls;
	unsigned int domain_activate_calls;
	unsigned int domain_deactivate_calls;
	unsigned int resend_checks;
	unsigned int resend_clears;
	unsigned int percpu_mask;
	unsigned int stage_counts[RUST_IRQ_CHIP_TRANSITION_STATE_STAGE_COUNT];
	unsigned int callback_calls[RUST_IRQ_CHIP_CALLBACK_COUNT];
	unsigned int warn_calls[RUST_IRQ_CHIP_TRANSITION_STATE_WARN_COUNT];
	unsigned int event_order[RUST_IRQ_CHIP_TRANSITION_STATE_EVENT_COUNT];
	unsigned int event_order_count;
	unsigned int failure_point;
	unsigned int failure_count;
};

void rust_irq_chip_test_reset(struct irq_chip_ctx *context, unsigned int state,
			      int depth);
void rust_irq_chip_test_mask(struct irq_chip_ctx *context);
void rust_irq_chip_test_mask_ack(struct irq_chip_ctx *context);
void rust_irq_chip_test_unmask(struct irq_chip_ctx *context);
void rust_irq_chip_test_unmask_threaded(struct irq_chip_ctx *context);
int rust_irq_chip_test_startup(struct irq_chip_ctx *context, bool resend,
			       bool force);
void rust_irq_chip_test_startup_managed(struct irq_chip_ctx *context);
int rust_irq_chip_test_activate(struct irq_chip_ctx *context);
int rust_irq_chip_test_activate_and_startup(struct irq_chip_ctx *context,
					    bool resend);
void rust_irq_chip_test_disable(struct irq_chip_ctx *context);
void rust_irq_chip_test_shutdown(struct irq_chip_ctx *context);
void rust_irq_chip_test_shutdown_and_deactivate(struct irq_chip_ctx *context);
void rust_irq_chip_test_percpu_enable(struct irq_chip_ctx *context,
				      unsigned int cpu);
void rust_irq_chip_test_percpu_disable(struct irq_chip_ctx *context,
				       unsigned int cpu);

#endif /* Native IRQ chip transition state KUnit tests */

#endif /* _LINUX_IRQ_CHIP_TRANSITION_RUST_H */
