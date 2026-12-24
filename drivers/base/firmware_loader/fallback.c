// SPDX-License-Identifier: GPL-2.0

#include <linux/types.h>
#include <linux/kconfig.h>
#include <linux/list.h>
#include <linux/security.h>
#include <linux/umh.h>
#include <linux/sysctl.h>
#include <linux/module.h>

#include "fallback.h"
#include "firmware.h"

/*
 * firmware fallback mechanism
 */

static LIST_HEAD(pending_fw_head);

/*
 * use small loading timeout for caching devices' firmware because all these
 * firmware images have been loaded successfully at lease once, also system is
 * ready for completing firmware loading now. The maximum size of firmware in
 * current distributions is about 2M bytes, so 10 secs should be enough.
 */
#ifndef CONFIG_RUST_FIRMWARE_LOAD_STATE
void fw_fallback_set_cache_timeout(void)
{
	fw_fallback_config.old_timeout = __firmware_loading_timeout();
	__fw_fallback_set_timeout(10);
}

/* Restores the timeout to the value last configured during normal operation */
void fw_fallback_set_default_timeout(void)
{
	__fw_fallback_set_timeout(fw_fallback_config.old_timeout);
}
#endif /* !CONFIG_RUST_FIRMWARE_LOAD_STATE */

#ifdef CONFIG_RUST_FIRMWARE_LOAD_STATE
struct list_head *rust_helper_firmware_load_pending_head(void)
{
	return &pending_fw_head;
}

struct list_head *
rust_helper_firmware_load_priv_pending(struct fw_priv *fw_priv)
{
	return &fw_priv->pending_list;
}

struct fw_priv *
rust_helper_firmware_load_priv_from_pending(struct list_head *node)
{
	return list_entry(node, struct fw_priv, pending_list);
}

int rust_helper_firmware_load_fallback_force_get(void)
{
	return READ_ONCE(fw_fallback_config.force_sysfs_fallback);
}

int rust_helper_firmware_load_fallback_ignore_get(void)
{
	return READ_ONCE(fw_fallback_config.ignore_sysfs_fallback);
}

int rust_helper_firmware_load_fallback_old_timeout_get(void)
{
	return READ_ONCE(fw_fallback_config.old_timeout);
}

void rust_helper_firmware_load_fallback_old_timeout_set(int timeout)
{
	WRITE_ONCE(fw_fallback_config.old_timeout, timeout);
}

int rust_helper_firmware_load_fallback_timeout_get(void)
{
	return READ_ONCE(fw_fallback_config.loading_timeout);
}

void rust_helper_firmware_load_fallback_timeout_set(int timeout)
{
	WRITE_ONCE(fw_fallback_config.loading_timeout, timeout);
}

long rust_helper_firmware_load_timeout_max(void)
{
	return MAX_JIFFY_OFFSET;
}

long rust_helper_firmware_load_timeout_schedule(void)
{
	return MAX_SCHEDULE_TIMEOUT;
}

long rust_helper_firmware_load_timeout_hz(void)
{
	return HZ;
}

int rust_helper_firmware_load_security_load_data(void)
{
	return security_kernel_load_data(LOADING_FIRMWARE, true);
}

long rust_helper_firmware_load_umh_read_lock_wait(long timeout)
{
	return usermodehelper_read_lock_wait(timeout);
}

int rust_helper_firmware_load_umh_read_trylock(void)
{
	return usermodehelper_read_trylock();
}

void rust_helper_firmware_load_umh_read_unlock(void)
{
	usermodehelper_read_unlock();
}

struct fw_sysfs *
rust_helper_firmware_load_create_instance(struct firmware *fw, const char *name,
					  struct device *device, u32 opt_flags)
{
	return fw_create_instance(fw, name, device, opt_flags);
}

int rust_helper_firmware_load_instance_error(struct fw_sysfs *fw_sysfs)
{
	return IS_ERR(fw_sysfs) ? PTR_ERR(fw_sysfs) : 0;
}

void rust_helper_firmware_load_instance_set_priv(struct fw_sysfs *fw_sysfs,
						 struct fw_priv *fw_priv)
{
	fw_sysfs->fw_priv = fw_priv;
}

struct fw_priv *
rust_helper_firmware_load_instance_priv_get(struct fw_sysfs *fw_sysfs)
{
	return fw_sysfs->fw_priv;
}

int rust_helper_firmware_load_device_add(struct device *device)
{
	return device_add(device);
}

void rust_helper_firmware_load_device_del(struct device *device)
{
	device_del(device);
}

void rust_helper_firmware_load_device_put(struct device *device)
{
	put_device(device);
}

void rust_helper_firmware_load_device_uevent_suppress(struct device *device,
						      bool suppress)
{
	dev_set_uevent_suppress(device, suppress);
}

int rust_helper_firmware_load_device_uevent_add(struct device *device)
{
	return kobject_uevent(&device->kobj, KOBJ_ADD);
}

void rust_helper_firmware_load_log_device_add(struct device *device)
{
	dev_err(device, "fw_load_sysfs_fallback: device_register failed\n");
}

void rust_helper_firmware_load_log_timeout(struct device *device,
					   const char *name)
{
	dev_dbg(device, "firmware: %s loading timed out\n", name);
}

void rust_helper_firmware_load_log_locked(struct device *device,
					  const char *name, int error)
{
	dev_err(device, "firmware: %s will not be loaded\n", name);
}

int rust_helper_firmware_load_warn_locked(int error)
{
	WARN_ON(error);
	return error;
}

void rust_helper_firmware_load_log_device_request(struct device *device,
						  const char *name)
{
	dev_dbg(device, "firmware: requesting %s\n", name);
}

void rust_helper_firmware_load_log_fallback_warn(struct device *device,
						 const char *name)
{
	dev_warn(device, "Falling back to sysfs fallback for: %s\n", name);
}

void rust_helper_firmware_load_log_fallback_debug(struct device *device,
						  const char *name)
{
	dev_dbg(device, "Falling back to sysfs fallback for: %s\n", name);
}

void rust_helper_firmware_load_log_ignore_once(void)
{
	pr_info_once("Ignoring firmware sysfs fallback due to sysctl knob\n");
}
#endif /* CONFIG_RUST_FIRMWARE_LOAD_STATE */

#ifdef CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST
void firmware_load_state_test_pending_add(struct fw_priv *fw_priv)
{
	mutex_lock(&fw_lock);
	list_add(&fw_priv->pending_list, &pending_fw_head);
	mutex_unlock(&fw_lock);
}

bool firmware_load_state_test_pending_contains(struct fw_priv *fw_priv)
{
	bool linked;

	mutex_lock(&fw_lock);
	linked = !list_empty(&fw_priv->pending_list);
	mutex_unlock(&fw_lock);
	return linked;
}

bool firmware_load_state_test_pending_empty(void)
{
	bool empty;

	mutex_lock(&fw_lock);
	empty = list_empty(&pending_fw_head);
	mutex_unlock(&fw_lock);
	return empty;
}
#endif /* CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST */

#ifndef CONFIG_RUST_FIRMWARE_LOAD_STATE
long firmware_loading_timeout(void)
{
	return __firmware_loading_timeout() > 0 ?
		__firmware_loading_timeout() * HZ : MAX_JIFFY_OFFSET;
}

int fw_sysfs_wait_timeout(struct fw_priv *fw_priv, long timeout)
{
	return __fw_state_wait_common(fw_priv, timeout);
}
#endif /* !CONFIG_RUST_FIRMWARE_LOAD_STATE */

#ifdef CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST
int firmware_load_state_test_load_sysfs_fallback(struct fw_sysfs *fw_sysfs,
						 long timeout)
{
	return fw_load_sysfs_fallback(fw_sysfs, timeout);
}

long firmware_load_state_test_loading_timeout(void)
{
	return firmware_loading_timeout();
}

int firmware_load_state_test_wait_timeout(struct fw_priv *fw_priv, long timeout)
{
	return fw_sysfs_wait_timeout(fw_priv, timeout);
}

bool firmware_load_state_test_force_fallback(u32 opt_flags)
{
	return fw_force_sysfs_fallback(opt_flags);
}

bool firmware_load_state_test_run_fallback(u32 opt_flags)
{
	return fw_run_sysfs_fallback(opt_flags);
}
#endif /* CONFIG_FIRMWARE_LOAD_STATE_KUNIT_TEST */

#ifndef CONFIG_RUST_FIRMWARE_LOAD_STATE
void kill_pending_fw_fallback_reqs(bool kill_all)
{
	struct fw_priv *fw_priv;
	struct fw_priv *next;

	mutex_lock(&fw_lock);
	list_for_each_entry_safe(fw_priv, next, &pending_fw_head,
				 pending_list) {
		if (kill_all || !fw_priv->need_uevent)
			 __fw_load_abort(fw_priv);
	}

	if (kill_all)
		fw_load_abort_all = true;

	mutex_unlock(&fw_lock);
}
#endif /* !CONFIG_RUST_FIRMWARE_LOAD_STATE */

/**
 * fw_load_sysfs_fallback() - load a firmware via the sysfs fallback mechanism
 * @fw_sysfs: firmware sysfs information for the firmware to load
 * @timeout: timeout to wait for the load
 *
 * In charge of constructing a sysfs fallback interface for firmware loading.
 **/
#ifndef CONFIG_RUST_FIRMWARE_LOAD_STATE
int fw_load_sysfs_fallback(struct fw_sysfs *fw_sysfs, long timeout)
{
	int retval = 0;
	struct device *f_dev = &fw_sysfs->dev;
	struct fw_priv *fw_priv = fw_sysfs->fw_priv;

	/* fall back on userspace loading */
	if (!fw_priv->data)
		fw_priv->is_paged_buf = true;

	dev_set_uevent_suppress(f_dev, true);

	retval = device_add(f_dev);
	if (retval) {
		dev_err(f_dev, "%s: device_register failed\n", __func__);
		goto err_put_dev;
	}

	mutex_lock(&fw_lock);
	if (fw_load_abort_all || fw_state_is_aborted(fw_priv)) {
		mutex_unlock(&fw_lock);
		retval = -EINTR;
		goto out;
	}

	/*
	 * device_add() exposes the loading interface before pending_list is
	 * linked into pending_fw_head, so fw_state_done() may run first.
	 */
	if (fw_state_is_done(fw_priv)) {
		mutex_unlock(&fw_lock);
		goto out;
	}

	list_add(&fw_priv->pending_list, &pending_fw_head);
	mutex_unlock(&fw_lock);

	if (fw_priv->opt_flags & FW_OPT_UEVENT) {
		fw_priv->need_uevent = true;
		dev_set_uevent_suppress(f_dev, false);
		dev_dbg(f_dev, "firmware: requesting %s\n", fw_priv->fw_name);
		kobject_uevent(&fw_sysfs->dev.kobj, KOBJ_ADD);
	} else {
		timeout = MAX_JIFFY_OFFSET;
	}

	retval = fw_sysfs_wait_timeout(fw_priv, timeout);
	if (retval < 0 && retval != -ENOENT) {
		mutex_lock(&fw_lock);
		fw_load_abort(fw_sysfs);
		mutex_unlock(&fw_lock);
	}

	if (fw_state_is_aborted(fw_priv)) {
		if (retval == -ERESTARTSYS)
			retval = -EINTR;
	} else if (fw_priv->is_paged_buf && !fw_priv->data)
		retval = -ENOMEM;

out:
	device_del(f_dev);
err_put_dev:
	put_device(f_dev);
	return retval;
}
#endif /* !CONFIG_RUST_FIRMWARE_LOAD_STATE */

#ifndef CONFIG_RUST_FIRMWARE_LOAD_STATE
int fw_load_from_user_helper(struct firmware *firmware, const char *name,
			     struct device *device, u32 opt_flags)
{
	struct fw_sysfs *fw_sysfs;
	long timeout;
	int ret;

	timeout = firmware_loading_timeout();
	if (opt_flags & FW_OPT_NOWAIT) {
		timeout = usermodehelper_read_lock_wait(timeout);
		if (!timeout) {
			dev_dbg(device, "firmware: %s loading timed out\n",
				name);
			return -EBUSY;
		}
	} else {
		ret = usermodehelper_read_trylock();
		if (WARN_ON(ret)) {
			dev_err(device, "firmware: %s will not be loaded\n",
				name);
			return ret;
		}
	}

	fw_sysfs = fw_create_instance(firmware, name, device, opt_flags);
	if (IS_ERR(fw_sysfs)) {
		ret = PTR_ERR(fw_sysfs);
		goto out_unlock;
	}

	fw_sysfs->fw_priv = firmware->priv;
	ret = fw_load_sysfs_fallback(fw_sysfs, timeout);

	if (!ret)
		ret = assign_fw(firmware, device);

out_unlock:
	usermodehelper_read_unlock();

	return ret;
}
#endif /* !CONFIG_RUST_FIRMWARE_LOAD_STATE */

#ifndef CONFIG_RUST_FIRMWARE_LOAD_STATE
bool fw_force_sysfs_fallback(u32 opt_flags)
{
	if (fw_fallback_config.force_sysfs_fallback)
		return true;
	if (!(opt_flags & FW_OPT_USERHELPER))
		return false;
	return true;
}

bool fw_run_sysfs_fallback(u32 opt_flags)
{
	int ret;

	if (fw_fallback_config.ignore_sysfs_fallback) {
		pr_info_once("Ignoring firmware sysfs fallback due to sysctl knob\n");
		return false;
	}

	if ((opt_flags & FW_OPT_NOFALLBACK_SYSFS))
		return false;

	/* Also permit LSMs and IMA to fail firmware sysfs fallback */
	ret = security_kernel_load_data(LOADING_FIRMWARE, true);
	if (ret < 0)
		return false;

	return fw_force_sysfs_fallback(opt_flags);
}
#endif /* !CONFIG_RUST_FIRMWARE_LOAD_STATE */

/**
 * firmware_fallback_sysfs() - use the fallback mechanism to find firmware
 * @fw: pointer to firmware image
 * @name: name of firmware file to look for
 * @device: device for which firmware is being loaded
 * @opt_flags: options to control firmware loading behaviour, as defined by
 *	       &enum fw_opt
 * @ret: return value from direct lookup which triggered the fallback mechanism
 *
 * This function is called if direct lookup for the firmware failed, it enables
 * a fallback mechanism through userspace by exposing a sysfs loading
 * interface. Userspace is in charge of loading the firmware through the sysfs
 * loading interface. This sysfs fallback mechanism may be disabled completely
 * on a system by setting the proc sysctl value ignore_sysfs_fallback to true.
 * If this is false we check if the internal API caller set the
 * @FW_OPT_NOFALLBACK_SYSFS flag, if so it would also disable the fallback
 * mechanism. A system may want to enforce the sysfs fallback mechanism at all
 * times, it can do this by setting ignore_sysfs_fallback to false and
 * force_sysfs_fallback to true.
 * Enabling force_sysfs_fallback is functionally equivalent to build a kernel
 * with CONFIG_FW_LOADER_USER_HELPER_FALLBACK.
 **/
#ifndef CONFIG_RUST_FIRMWARE_LOAD_STATE
int firmware_fallback_sysfs(struct firmware *fw, const char *name,
			    struct device *device,
			    u32 opt_flags,
			    int ret)
{
	if (!fw_run_sysfs_fallback(opt_flags))
		return ret;

	if (!(opt_flags & FW_OPT_NO_WARN))
		dev_warn(device, "Falling back to sysfs fallback for: %s\n",
				 name);
	else
		dev_dbg(device, "Falling back to sysfs fallback for: %s\n",
				name);
	return fw_load_from_user_helper(fw, name, device, opt_flags);
}
#endif /* !CONFIG_RUST_FIRMWARE_LOAD_STATE */
