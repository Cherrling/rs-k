/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_GPIO_DESCRIPTOR_STATE_RUST_H
#define _LINUX_GPIO_DESCRIPTOR_STATE_RUST_H

#include <linux/cdev.h>
#include <linux/device.h>
#include <linux/gpio/consumer.h>
#include <linux/gpio/driver.h>
#include <linux/list.h>
#include <linux/notifier.h>
#include <linux/srcu.h>
#include <linux/types.h>
#include <linux/workqueue.h>

struct fwnode_handle;

/*
 * These GPIO descriptor layouts are private to drivers/gpio/gpiolib.c,
 * gpiolib-devres.c, and the native Rust state implementation. Keeping the
 * exact C layout in one projection header lets Rust own state transitions
 * without introducing a parallel representation.
 */
struct gpio_device {
	struct device dev;
	struct cdev chrdev;
	int id;
	struct module *owner;
	struct gpio_chip __rcu *chip;
	struct gpio_desc *descs;
	unsigned long *valid_mask;
	struct srcu_struct desc_srcu;
	unsigned int base;
	u16 ngpio;
	bool can_sleep;
	const char *label;
	void *data;
	struct list_head list;
	struct raw_notifier_head line_state_notifier;
	rwlock_t line_state_lock;
	struct workqueue_struct *line_state_wq;
	struct blocking_notifier_head device_notifier;
	struct srcu_struct srcu;
#ifdef CONFIG_PINCTRL
	struct list_head pin_ranges;
#endif
};

struct gpio_array {
	struct gpio_desc **desc;
	unsigned int size;
	struct gpio_device *gdev;
	unsigned long *get_mask;
	unsigned long *set_mask;
	unsigned long invert_mask[];
};

struct gpio_desc_label {
	struct rcu_head rh;
	char str[];
};

struct gpio_desc {
	struct gpio_device *gdev;
	unsigned long flags;
#define GPIOD_FLAG_REQUESTED 0
#define GPIOD_FLAG_IS_OUT 1
#define GPIOD_FLAG_EXPORT 2
#define GPIOD_FLAG_SYSFS 3
#define GPIOD_FLAG_ACTIVE_LOW 6
#define GPIOD_FLAG_OPEN_DRAIN 7
#define GPIOD_FLAG_OPEN_SOURCE 8
#define GPIOD_FLAG_USED_AS_IRQ 9
#define GPIOD_FLAG_IRQ_IS_ENABLED 10
#define GPIOD_FLAG_IS_HOGGED 11
#define GPIOD_FLAG_TRANSITORY 12
#define GPIOD_FLAG_PULL_UP 13
#define GPIOD_FLAG_PULL_DOWN 14
#define GPIOD_FLAG_BIAS_DISABLE 15
#define GPIOD_FLAG_EDGE_RISING 16
#define GPIOD_FLAG_EDGE_FALLING 17
#define GPIOD_FLAG_EVENT_CLOCK_REALTIME 18
#define GPIOD_FLAG_EVENT_CLOCK_HTE 19
#define GPIOD_FLAG_SHARED 20
#define GPIOD_FLAG_SHARED_PROXY 21
	struct gpio_desc_label __rcu *label;
	const char *name;
#ifdef CONFIG_OF_DYNAMIC
	struct device_node *hog;
#endif
#ifdef CONFIG_GPIO_CDEV
	unsigned int debounce_period_us;
#endif
};

struct gpio_chip_guard {
	struct gpio_device *gdev;
	struct gpio_chip *gc;
	int idx;
};

struct gpio_desc *gpiod_find_and_request(struct device *consumer,
					 struct fwnode_handle *fwnode,
					 const char *con_id, unsigned int idx,
					 enum gpiod_flags flags,
					 const char *label,
					 bool platform_lookup_allowed);
int gpiod_request_commit(struct gpio_desc *desc, const char *label);
int gpiod_request(struct gpio_desc *desc, const char *label);
void gpiod_free_commit(struct gpio_desc *desc);
void gpiod_free(struct gpio_desc *desc);
int gpiod_configure_flags(struct gpio_desc *desc, const char *con_id,
			  unsigned long lflags, enum gpiod_flags dflags);
int gpiod_hog(struct gpio_desc *desc, const char *name, unsigned long lflags,
	      enum gpiod_flags dflags);

#ifdef CONFIG_RUST_GPIO_DESCRIPTOR_STATE

bool rust_helper_gpio_descriptor_ptr_is_err(const void *ptr);
bool rust_helper_gpio_descriptor_ptr_is_err_or_null(const void *ptr);
long rust_helper_gpio_descriptor_ptr_err(const void *ptr);
void *rust_helper_gpio_descriptor_err_ptr(int error);
int rust_helper_gpio_descriptor_validate_desc(const struct gpio_desc *desc,
					      const char *func);
void rust_helper_gpio_descriptor_might_sleep(void);

bool rust_helper_gpio_descriptor_try_module_get(struct gpio_device *gdev);
void rust_helper_gpio_descriptor_module_put(struct gpio_device *gdev);
void rust_helper_gpio_descriptor_gpio_device_get(struct gpio_device *gdev);
void rust_helper_gpio_descriptor_gpio_device_put(struct gpio_device *gdev);

int rust_helper_gpio_descriptor_devices_srcu_lock(void);
void rust_helper_gpio_descriptor_devices_srcu_unlock(int index);
int rust_helper_gpio_descriptor_device_srcu_lock(struct gpio_device *gdev);
void rust_helper_gpio_descriptor_device_srcu_unlock(struct gpio_device *gdev,
						    int index);
struct gpio_chip *
rust_helper_gpio_descriptor_device_chip(struct gpio_device *gdev);

unsigned long
rust_helper_gpio_descriptor_flags_read(const struct gpio_desc *desc);
void rust_helper_gpio_descriptor_flags_write(struct gpio_desc *desc,
					     unsigned long flags);
void rust_helper_gpio_descriptor_flags_set(struct gpio_desc *desc,
					   unsigned long bit);
void rust_helper_gpio_descriptor_flags_clear(struct gpio_desc *desc,
					     unsigned long bit);
bool rust_helper_gpio_descriptor_flags_test_and_set(struct gpio_desc *desc,
						    unsigned long bit);

struct gpio_desc_label *
rust_helper_gpio_descriptor_label_alloc(const char *label);
struct gpio_desc_label *
rust_helper_gpio_descriptor_label_publish(struct gpio_desc *desc,
					  struct gpio_desc_label *label);
void rust_helper_gpio_descriptor_label_retire(struct gpio_desc *desc,
					      struct gpio_desc_label *label);
void rust_helper_gpio_descriptor_debounce_clear(struct gpio_desc *desc);
void rust_helper_gpio_descriptor_hog_clear(struct gpio_desc *desc);

bool rust_helper_gpio_descriptor_chip_has_request(const struct gpio_chip *gc);
int rust_helper_gpio_descriptor_chip_request(struct gpio_chip *gc,
					     unsigned int offset);
bool rust_helper_gpio_descriptor_chip_has_free(const struct gpio_chip *gc);
void rust_helper_gpio_descriptor_chip_free(struct gpio_chip *gc,
					   unsigned int offset);
bool rust_helper_gpio_descriptor_chip_has_get_direction(
	const struct gpio_chip *gc);
int rust_helper_gpio_descriptor_desc_get_direction(struct gpio_desc *desc);
bool rust_helper_gpio_descriptor_chip_line_is_valid(const struct gpio_chip *gc,
						    unsigned int offset);
int rust_helper_gpio_descriptor_desc_hwgpio(const struct gpio_desc *desc);
struct gpio_desc *
rust_helper_gpio_descriptor_chip_get_desc(struct gpio_chip *gc,
					  unsigned int hwnum);
struct gpio_device *
rust_helper_gpio_descriptor_desc_gpio_device(struct gpio_desc *desc);
bool rust_helper_gpio_descriptor_desc_is_active_low(
	const struct gpio_desc *desc);
int rust_helper_gpio_descriptor_desc_set_transitory(struct gpio_desc *desc,
						    bool transitory);
int rust_helper_gpio_descriptor_desc_direction_input_nonotify(
	struct gpio_desc *desc);
int rust_helper_gpio_descriptor_desc_direction_output_nonotify(
	struct gpio_desc *desc, int value);
void rust_helper_gpio_descriptor_line_notify(struct gpio_desc *desc,
					     unsigned long action);

void rust_helper_gpio_descriptor_debug_request_status(struct gpio_desc *desc,
						      int result);
void rust_helper_gpio_descriptor_warn_enforced_open_drain(
	struct gpio_desc *desc);
void rust_helper_gpio_descriptor_error_multiple_pull(struct gpio_desc *desc);
void rust_helper_gpio_descriptor_debug_no_flags(struct gpio_desc *desc,
						const char *name);
void rust_helper_gpio_descriptor_debug_hogged(struct gpio_desc *desc,
					      const char *name,
					      unsigned int dflags);
void rust_helper_gpio_descriptor_debug_lookup_platform(struct device *consumer);
void rust_helper_gpio_descriptor_debug_no_consumer(struct device *consumer,
						   const char *name);
void rust_helper_gpio_descriptor_error_setup(struct device *consumer,
					     const char *name, int result);
void rust_helper_gpio_descriptor_debug_non_exclusive(struct device *consumer,
						     const char *name);
void rust_helper_gpio_descriptor_error_own_desc_get(struct gpio_chip *gc,
						    const char *name);
void rust_helper_gpio_descriptor_error_own_desc_setup(struct gpio_chip *gc,
						      const char *name);
void rust_helper_gpio_descriptor_error_hog(struct gpio_desc *desc,
					   const char *name, unsigned int hwnum,
					   int result);
void rust_helper_gpio_descriptor_debug_array(struct device *dev,
					     struct gpio_array *array_info);

int rust_helper_gpio_descriptor_count(struct device *dev, const char *con_id);
struct fwnode_handle *
rust_helper_gpio_descriptor_dev_fwnode(struct device *dev);
const char *rust_helper_gpio_descriptor_dev_name(struct device *dev);
struct gpio_desc *rust_helper_gpio_descriptor_lookup_fwnode(
	struct fwnode_handle *fwnode, struct device *consumer,
	const char *con_id, unsigned int idx, enum gpiod_flags *flags,
	unsigned long *lookupflags);
struct gpio_desc *rust_helper_gpio_descriptor_lookup_platform(
	struct device *consumer, const char *con_id, unsigned int idx,
	unsigned long *lookupflags);
int rust_helper_gpio_descriptor_shared_add_proxy_lookup(
	struct device *consumer, struct fwnode_handle *fwnode,
	const char *con_id, unsigned long lookupflags);

void *rust_helper_gpio_descriptor_alloc(size_t size);
void *rust_helper_gpio_descriptor_realloc_zero(void *ptr, size_t size);
void rust_helper_gpio_descriptor_free(void *ptr);
unsigned long rust_helper_gpio_descriptor_bits_to_longs(unsigned int bits);
void rust_helper_gpio_descriptor_bitmap_set(unsigned long *mask,
					    unsigned long start,
					    unsigned long nbits);
void rust_helper_gpio_descriptor_bit_set(unsigned long *mask, unsigned long nr);
void rust_helper_gpio_descriptor_bit_clear(unsigned long *mask,
					   unsigned long nr);
bool rust_helper_gpio_descriptor_bitmap_full(const unsigned long *mask,
					     unsigned long nbits);

int rust_helper_gpio_descriptor_devm_add_single(struct device *dev,
						struct gpio_desc *desc);
int rust_helper_gpio_descriptor_devm_add_array(struct device *dev,
					       struct gpio_descs *descs);
bool rust_helper_gpio_descriptor_devm_is_single_added(struct device *dev,
						      struct gpio_desc *desc);
void rust_helper_gpio_descriptor_devm_release_single(struct device *dev,
						     struct gpio_desc *desc);
void rust_helper_gpio_descriptor_devm_release_array(struct device *dev,
						    struct gpio_descs *descs);
int rust_helper_gpio_descriptor_devm_remove_single(struct device *dev,
						   struct gpio_desc *desc);
bool rust_helper_gpio_descriptor_warn_on(bool condition);

#endif /* CONFIG_RUST_GPIO_DESCRIPTOR_STATE */

#ifdef CONFIG_GPIO_DESCRIPTOR_STATE_KUNIT_TEST

#define RUST_GPIO_DESCRIPTOR_STAGE_FWNODE_ENTRY 0
#define RUST_GPIO_DESCRIPTOR_STAGE_GET_ENTRY 1
#define RUST_GPIO_DESCRIPTOR_STAGE_GET_OPTIONAL_ENTRY 2
#define RUST_GPIO_DESCRIPTOR_STAGE_GET_INDEX_ENTRY 3
#define RUST_GPIO_DESCRIPTOR_STAGE_GET_INDEX_OPTIONAL_ENTRY 4
#define RUST_GPIO_DESCRIPTOR_STAGE_GET_ARRAY_ENTRY 5
#define RUST_GPIO_DESCRIPTOR_STAGE_GET_ARRAY_OPTIONAL_ENTRY 6
#define RUST_GPIO_DESCRIPTOR_STAGE_PUT_ENTRY 7
#define RUST_GPIO_DESCRIPTOR_STAGE_PUT_ARRAY_ENTRY 8
#define RUST_GPIO_DESCRIPTOR_STAGE_OWN_GET_ENTRY 9
#define RUST_GPIO_DESCRIPTOR_STAGE_OWN_FREE_ENTRY 10
#define RUST_GPIO_DESCRIPTOR_STAGE_DEVM_GET_ENTRY 11
#define RUST_GPIO_DESCRIPTOR_STAGE_DEVM_GET_OPTIONAL_ENTRY 12
#define RUST_GPIO_DESCRIPTOR_STAGE_DEVM_GET_INDEX_ENTRY 13
#define RUST_GPIO_DESCRIPTOR_STAGE_DEVM_FWNODE_ENTRY 14
#define RUST_GPIO_DESCRIPTOR_STAGE_DEVM_GET_INDEX_OPTIONAL_ENTRY 15
#define RUST_GPIO_DESCRIPTOR_STAGE_DEVM_GET_ARRAY_ENTRY 16
#define RUST_GPIO_DESCRIPTOR_STAGE_DEVM_GET_ARRAY_OPTIONAL_ENTRY 17
#define RUST_GPIO_DESCRIPTOR_STAGE_DEVM_PUT_ENTRY 18
#define RUST_GPIO_DESCRIPTOR_STAGE_DEVM_UNHINGE_ENTRY 19
#define RUST_GPIO_DESCRIPTOR_STAGE_DEVM_PUT_ARRAY_ENTRY 20
#define RUST_GPIO_DESCRIPTOR_STAGE_FIND_ENTRY 21
#define RUST_GPIO_DESCRIPTOR_STAGE_REQUEST_ENTRY 22
#define RUST_GPIO_DESCRIPTOR_STAGE_REQUEST_COMMIT_ENTRY 23
#define RUST_GPIO_DESCRIPTOR_STAGE_FREE_COMMIT_ENTRY 24
#define RUST_GPIO_DESCRIPTOR_STAGE_FREE_ENTRY 25
#define RUST_GPIO_DESCRIPTOR_STAGE_CONFIGURE_ENTRY 26
#define RUST_GPIO_DESCRIPTOR_STAGE_HOG_ENTRY 27
#define RUST_GPIO_DESCRIPTOR_STAGE_PROVIDER_REQUEST 28
#define RUST_GPIO_DESCRIPTOR_STAGE_PROVIDER_FREE 29
#define RUST_GPIO_DESCRIPTOR_STAGE_LABEL_PUBLISH 30
#define RUST_GPIO_DESCRIPTOR_STAGE_ARRAY_REALLOC 31
#define RUST_GPIO_DESCRIPTOR_STAGE_ARRAY_ROLLBACK 32
#define RUST_GPIO_DESCRIPTOR_STAGE_DEVM_ADD 33
#define RUST_GPIO_DESCRIPTOR_STAGE_DEVM_RELEASE 34
#define RUST_GPIO_DESCRIPTOR_STAGE_REQUEST_ROLLBACK 35
#define RUST_GPIO_DESCRIPTOR_STAGE_CONFIGURE_ROLLBACK 36

#define RUST_GPIO_DESCRIPTOR_FAIL_MODULE_GET 0
#define RUST_GPIO_DESCRIPTOR_FAIL_LABEL_ALLOC 1
#define RUST_GPIO_DESCRIPTOR_FAIL_ARRAY_ALLOC 2
#define RUST_GPIO_DESCRIPTOR_FAIL_ARRAY_GROW 3
#define RUST_GPIO_DESCRIPTOR_FAIL_DEVM_ADD 4

void rust_gpio_descriptor_test_reset(void);
u32 rust_gpio_descriptor_test_count(u32 stage);
u32 rust_gpio_descriptor_test_failure_count(void);
void rust_gpio_descriptor_test_fail_next(u32 failure);

#endif /* CONFIG_GPIO_DESCRIPTOR_STATE_KUNIT_TEST */

#endif /* _LINUX_GPIO_DESCRIPTOR_STATE_RUST_H */
