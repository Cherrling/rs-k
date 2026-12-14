/* SPDX-License-Identifier: GPL-2.0 */
#ifndef _LINUX_SYSFS_ATTRIBUTE_STATE_RUST_H
#define _LINUX_SYSFS_ATTRIBUTE_STATE_RUST_H

#include <linux/fs.h>
#include <linux/seq_file.h>
#include <linux/sysfs.h>

#ifdef CONFIG_RUST_SYSFS_ATTRIBUTE_STATE
int rust_sysfs_kf_seq_show(struct seq_file *sf, void *v);
ssize_t rust_sysfs_kf_bin_read(struct kernfs_open_file *of, char *buf,
			       size_t count, loff_t pos);
ssize_t rust_sysfs_kf_read(struct kernfs_open_file *of, char *buf, size_t count,
			   loff_t pos);
ssize_t rust_sysfs_kf_write(struct kernfs_open_file *of, char *buf,
			    size_t count, loff_t pos);
ssize_t rust_sysfs_kf_bin_write(struct kernfs_open_file *of, char *buf,
				size_t count, loff_t pos);

struct kobject *rust_helper_sysfs_file_kobj(struct kernfs_node *kn);
void rust_helper_sysfs_lockdep_assert_held(struct kernfs_node *kn);
const struct sysfs_ops *rust_helper_sysfs_kobject_ops(struct kobject *kobj);
bool rust_helper_sysfs_ops_has_show(const struct sysfs_ops *ops);
bool rust_helper_sysfs_ops_has_store(const struct sysfs_ops *ops);
ssize_t rust_helper_sysfs_ops_show(const struct sysfs_ops *ops,
				   struct kobject *kobj, void *priv, char *buf);
ssize_t rust_helper_sysfs_ops_store(const struct sysfs_ops *ops,
				    struct kobject *kobj, void *priv,
				    const char *buf, size_t count);
ssize_t rust_helper_sysfs_seq_get_buf(struct seq_file *sf, char **buf);
void rust_helper_sysfs_seq_commit(struct seq_file *sf, ssize_t count);
void rust_helper_sysfs_warn_missing_show(void);
void rust_helper_sysfs_warn_bad_show_count(ssize_t count,
					   const struct sysfs_ops *ops);
void rust_helper_sysfs_warn_bad_read_buffer(void);
void rust_helper_sysfs_warn_bad_read_count(size_t count,
					   const struct sysfs_ops *ops);
char *rust_helper_sysfs_prealloc_buf(struct kernfs_open_file *of);
loff_t rust_helper_sysfs_file_size(struct kernfs_open_file *of);
bool rust_helper_sysfs_bin_has_read(const struct bin_attribute *battr);
bool rust_helper_sysfs_bin_has_write(const struct bin_attribute *battr);
bool rust_helper_sysfs_bin_has_mmap(const struct bin_attribute *battr);
ssize_t rust_helper_sysfs_bin_read(struct kernfs_open_file *of, char *buf,
				   size_t count, loff_t pos);
ssize_t rust_helper_sysfs_bin_write(struct kernfs_open_file *of, char *buf,
				    size_t count, loff_t pos);

const char *rust_helper_sysfs_attr_name(const struct attribute *attr);
umode_t rust_helper_sysfs_attr_mode(const struct attribute *attr);
const char *rust_helper_sysfs_bin_name(const struct bin_attribute *battr);
umode_t rust_helper_sysfs_bin_mode(const struct bin_attribute *battr);
size_t rust_helper_sysfs_bin_size(const struct bin_attribute *battr);
struct kernfs_node *rust_helper_sysfs_kobject_sd(struct kobject *kobj);
void rust_helper_sysfs_get_ownership(struct kobject *kobj, kuid_t *uid,
				     kgid_t *gid);
void rust_helper_sysfs_warn_invalid_create(struct kobject *kobj,
					   const struct attribute *attr);
void rust_helper_sysfs_warn_invalid_bin(struct kobject *kobj,
					const struct bin_attribute *battr);
void rust_helper_sysfs_warn_missing_ops(struct kobject *kobj);
const struct kernfs_ops *
rust_helper_sysfs_select_file_ops(umode_t mode, bool has_show, bool has_store);
const struct kernfs_ops *
rust_helper_sysfs_select_bin_ops(bool has_read, bool has_write, bool has_mmap);
struct lock_class_key *
rust_helper_sysfs_attribute_lock_key(const struct attribute *attr);
bool rust_helper_sysfs_is_error(const void *pointer);
long rust_helper_sysfs_ptr_error(const void *pointer);
void rust_helper_sysfs_warn_duplicate(struct kernfs_node *parent,
				      const struct attribute *attr);
umode_t rust_helper_sysfs_node_mode(struct kernfs_node *kn);
int rust_helper_sysfs_set_node_mode(struct kernfs_node *kn, umode_t mode);
void rust_helper_sysfs_warn_missing_self(void);
#endif

#ifdef CONFIG_SYSFS_ATTRIBUTE_STATE_KUNIT_TEST
void rust_sysfs_attribute_test_reset(void);
u32 rust_sysfs_attribute_test_count(u32 stage);
void rust_sysfs_attribute_test_fail_next(u32 stage);
u32 rust_sysfs_attribute_test_failure_count(void);
void rust_sysfs_attribute_test_observe_concurrent(void);
#endif

#endif /* _LINUX_SYSFS_ATTRIBUTE_STATE_RUST_H */
