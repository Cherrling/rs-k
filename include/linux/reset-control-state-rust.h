/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_RESET_CONTROL_STATE_RUST_H
#define _LINUX_RESET_CONTROL_STATE_RUST_H

#include <linux/atomic.h>
#include <linux/kref.h>
#include <linux/list.h>
#include <linux/mutex.h>
#include <linux/reset-controller.h>
#include <linux/reset.h>
#include <linux/srcu.h>
#include <linux/types.h>

struct device;
struct fwnode_handle;

/*
 * These reset-control layouts are private to drivers/reset/core.c and its
 * native Rust state implementation. Keeping the exact C layout in one
 * projection header lets Rust own state transitions without introducing a
 * parallel representation.
 */
struct reset_control {
	struct reset_controller_dev __rcu *rcdev;
	struct srcu_struct srcu;
	struct list_head list;
	unsigned int id;
	struct kref refcnt;
	bool acquired;
	bool shared;
	bool array;
	atomic_t deassert_count;
	atomic_t triggered_count;
	struct mutex lock;
};

struct reset_control_array {
	struct reset_control base;
	unsigned int num_rstcs;
	struct reset_control *rstc[] __counted_by(num_rstcs);
};

struct reset_control *
reset_control_state_get_internal(struct reset_controller_dev *rcdev,
				 unsigned int index,
				 enum reset_control_flags flags);
void reset_control_state_detach_controller(
	struct reset_controller_dev *rcdev);

#ifdef CONFIG_RUST_RESET_CONTROL_STATE

void rust_helper_reset_control_controller_lock(
	struct reset_controller_dev *rcdev);
void rust_helper_reset_control_controller_unlock(
	struct reset_controller_dev *rcdev);
void rust_helper_reset_control_handle_lock(struct reset_control *rstc);
void rust_helper_reset_control_handle_unlock(struct reset_control *rstc);

int rust_helper_reset_control_srcu_init(struct reset_control *rstc);
void rust_helper_reset_control_srcu_cleanup(struct reset_control *rstc);
int rust_helper_reset_control_srcu_lock(struct reset_control *rstc);
void rust_helper_reset_control_srcu_unlock(struct reset_control *rstc,
					   int index);
void rust_helper_reset_control_srcu_synchronize(struct reset_control *rstc);
struct reset_controller_dev *
rust_helper_reset_control_srcu_dereference(struct reset_control *rstc);
void rust_helper_reset_control_srcu_assign(struct reset_control *rstc,
					   struct reset_controller_dev *rcdev);
void rust_helper_reset_control_srcu_assign_null(struct reset_control *rstc);
struct reset_controller_dev *
rust_helper_reset_control_srcu_replace_null(struct reset_control *rstc);

struct reset_control *
rust_helper_reset_control_list_first(struct reset_controller_dev *rcdev);
struct reset_control *
rust_helper_reset_control_list_next(struct reset_control *rstc,
				    struct reset_controller_dev *rcdev);
void rust_helper_reset_control_list_add(struct reset_control *rstc,
					struct reset_controller_dev *rcdev);
void rust_helper_reset_control_list_del(struct reset_control *rstc);

void *rust_helper_reset_control_alloc(size_t size);
void *rust_helper_reset_control_array_alloc(unsigned int count);
void rust_helper_reset_control_free(void *ptr);
void rust_helper_reset_control_array_set_count(
	struct reset_control_array *array, unsigned int count);
unsigned int rust_helper_reset_control_array_count(
	struct reset_control_array *array);
struct reset_control *
rust_helper_reset_control_array_get(struct reset_control_array *array,
				    unsigned int index);
void rust_helper_reset_control_array_set(struct reset_control_array *array,
					 unsigned int index,
					 struct reset_control *rstc);
void rust_helper_reset_control_array_mark(struct reset_control_array *array);

void rust_helper_reset_control_kref_init(struct reset_control *rstc);
void rust_helper_reset_control_kref_get(struct reset_control *rstc);
bool rust_helper_reset_control_kref_dec_and_test(struct reset_control *rstc);
unsigned int rust_helper_reset_control_kref_read(
	struct reset_control *rstc);
void rust_helper_reset_control_mutex_init(struct reset_control *rstc);
void rust_helper_reset_control_mutex_destroy(struct reset_control *rstc);

bool rust_helper_reset_control_try_module_get(
	struct reset_controller_dev *rcdev);
void rust_helper_reset_control_module_put(
	struct reset_controller_dev *rcdev);
void rust_helper_reset_control_get_device(
	struct reset_controller_dev *rcdev);
void rust_helper_reset_control_put_device(
	struct reset_controller_dev *rcdev);

int rust_helper_reset_control_deassert_read(struct reset_control *rstc);
int rust_helper_reset_control_deassert_inc_return(
	struct reset_control *rstc);
int rust_helper_reset_control_deassert_dec_return(
	struct reset_control *rstc);
int rust_helper_reset_control_triggered_read(struct reset_control *rstc);
int rust_helper_reset_control_triggered_inc_return(
	struct reset_control *rstc);
int rust_helper_reset_control_triggered_dec_return(
	struct reset_control *rstc);

void *rust_helper_reset_control_devres_single_alloc(bool deasserted);
void rust_helper_reset_control_devres_single_set(void *res,
						 struct reset_control *rstc);
void *rust_helper_reset_control_devres_bulk_alloc(bool deasserted);
void rust_helper_reset_control_devres_bulk_set(void *res, int count,
					       struct reset_control_bulk_data *rstcs);
void rust_helper_reset_control_devres_add(struct device *dev, void *res);
void rust_helper_reset_control_devres_free(void *res);

bool rust_helper_reset_control_ptr_is_err_or_null(const void *ptr);
bool rust_helper_reset_control_ptr_is_err(const void *ptr);
struct reset_control *
rust_helper_reset_control_err_ptr(int error);
long rust_helper_reset_control_ptr_err(const void *ptr);
bool rust_helper_reset_control_warn_on(bool condition);
void rust_helper_reset_control_warn_unacquired(
	struct reset_controller_dev *rcdev, unsigned int id);

bool rust_helper_reset_control_acpi_try(struct device *dev, bool optional,
					int *result);
int rust_helper_reset_control_fwnode_count(struct fwnode_handle *fwnode);
struct fwnode_handle *rust_helper_reset_control_dev_fwnode(struct device *dev);

#endif /* CONFIG_RUST_RESET_CONTROL_STATE */

#ifdef CONFIG_RESET_CONTROL_STATE_KUNIT_TEST

#define RUST_RESET_CONTROL_STAGE_RESET_ENTRY 0
#define RUST_RESET_CONTROL_STAGE_BULK_RESET_ENTRY 1
#define RUST_RESET_CONTROL_STAGE_REARM_ENTRY 2
#define RUST_RESET_CONTROL_STAGE_ASSERT_ENTRY 3
#define RUST_RESET_CONTROL_STAGE_BULK_ASSERT_ENTRY 4
#define RUST_RESET_CONTROL_STAGE_DEASSERT_ENTRY 5
#define RUST_RESET_CONTROL_STAGE_BULK_DEASSERT_ENTRY 6
#define RUST_RESET_CONTROL_STAGE_STATUS_ENTRY 7
#define RUST_RESET_CONTROL_STAGE_ACQUIRE_ENTRY 8
#define RUST_RESET_CONTROL_STAGE_BULK_ACQUIRE_ENTRY 9
#define RUST_RESET_CONTROL_STAGE_RELEASE_ENTRY 10
#define RUST_RESET_CONTROL_STAGE_BULK_RELEASE_ENTRY 11
#define RUST_RESET_CONTROL_STAGE_PUT_ENTRY 12
#define RUST_RESET_CONTROL_STAGE_BULK_PUT_ENTRY 13
#define RUST_RESET_CONTROL_STAGE_BULK_GET_ENTRY 14
#define RUST_RESET_CONTROL_STAGE_DEVM_GET_ENTRY 15
#define RUST_RESET_CONTROL_STAGE_DEVM_BULK_GET_ENTRY 16
#define RUST_RESET_CONTROL_STAGE_DEVICE_RESET_ENTRY 17
#define RUST_RESET_CONTROL_STAGE_FWNODE_ARRAY_ENTRY 18
#define RUST_RESET_CONTROL_STAGE_DEVM_ARRAY_ENTRY 19
#define RUST_RESET_CONTROL_STAGE_INTERNAL_GET_ENTRY 20
#define RUST_RESET_CONTROL_STAGE_INTERNAL_DETACH_ENTRY 21
#define RUST_RESET_CONTROL_STAGE_ARRAY_RESET 22
#define RUST_RESET_CONTROL_STAGE_ARRAY_REARM 23
#define RUST_RESET_CONTROL_STAGE_ARRAY_ASSERT 24
#define RUST_RESET_CONTROL_STAGE_ARRAY_DEASSERT 25
#define RUST_RESET_CONTROL_STAGE_ARRAY_ACQUIRE 26
#define RUST_RESET_CONTROL_STAGE_ARRAY_RELEASE 27
#define RUST_RESET_CONTROL_STAGE_FINAL_RELEASE 28
#define RUST_RESET_CONTROL_STAGE_DEVM_DEASSERT 29
#define RUST_RESET_CONTROL_STAGE_BULK_ROLLBACK 30
#define RUST_RESET_CONTROL_STAGE_PROVIDER_ACTION 31
#define RUST_RESET_CONTROL_STAGE_ALLOCATION_ROLLBACK 32

#define RUST_RESET_CONTROL_FAIL_HANDLE_ALLOC 0
#define RUST_RESET_CONTROL_FAIL_SRCU_INIT 1
#define RUST_RESET_CONTROL_FAIL_MODULE_GET 2
#define RUST_RESET_CONTROL_FAIL_DEVRES_ALLOC 3
#define RUST_RESET_CONTROL_FAIL_ARRAY_ALLOC 4
#define RUST_RESET_CONTROL_FAIL_BULK_ACTION 5

struct reset_control *
reset_control_test_get_handle(struct reset_controller_dev *rcdev,
			      unsigned int index,
			      enum reset_control_flags flags);
void rust_reset_control_test_reset(void);
u32 rust_reset_control_test_count(u32 stage);
u32 rust_reset_control_test_failure_count(void);
void rust_reset_control_test_fail_next(u32 failure);
unsigned int rust_reset_control_test_refcount(struct reset_control *rstc);

#endif /* CONFIG_RESET_CONTROL_STATE_KUNIT_TEST */

#endif /* _LINUX_RESET_CONTROL_STATE_RUST_H */
